//! AST -> Doc lowering。
//!
//! 这里采用外部 emitter，而不是把“生成字符串”的方法塞回 AST 节点本身。
//! 这样 AST 仍保持纯语法数据，Generate 只在这一层处理名字解析、括号优先级、
//! 布局意图，以及基于稳定 metadata 的可选注释输出。

mod expr;
mod luau_inlining;
mod names;
mod stmt;
mod syntax;

use crate::ast::{AstBlock, AstFeature, AstModule, AstTargetDialect, collect_ast_features};
use crate::decompile::{DecompileContext, DecompileDialect, DecompileError, DecompileState};
use crate::generate::doc::Doc;
use crate::hir::HirProtoRef;
use names::NameResolver;

use super::common::{
    GenerateMode, GenerateOptions, GeneratedChunk, GeneratedChunkKind,
};
use super::error::GenerateError;
use super::render::render_doc;

const PREC_OR: u8 = 1;
const PREC_AND: u8 = 2;
const PREC_COMPARE: u8 = 3;
const PREC_BIT_OR: u8 = 4;
const PREC_BIT_XOR: u8 = 5;
const PREC_BIT_AND: u8 = 6;
const PREC_SHIFT: u8 = 7;
const PREC_CONCAT: u8 = 8;
const PREC_ADD: u8 = 9;
const PREC_MUL: u8 = 10;
const PREC_UNARY: u8 = 11;
const PREC_POW: u8 = 12;
const PREC_LITERAL: u8 = 13;
const PREC_PREFIX: u8 = 14;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Assoc {
    Left,
    Right,
    Non,
    /// 完全关联：`a op (b op c)` == `(a op b) op c`，同优先级时
    /// 两侧都不需要括号。
    Full,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ExprSide {
    Standalone,
    Left,
    Right,
}

/// Generate 对外入口。
pub(crate) fn generate_chunk(
    state: &mut DecompileState,
    context: &DecompileContext<'_>,
) -> Result<(), DecompileError> {
    let options = &context.options.generate;
    let number_is_f32 = state
        .require_raw_chunk()?
        .header
        .puc_lua_layout()
        .is_some_and(|layout| !layout.integral_number && layout.number_size == 4);
    let hir = state.require_hir()?;
    let module = state.require_readability()?;
    let required_inlining = !hir.required_luau_inlining.is_empty();
    let unproven_inlining = required_inlining
        && (context.requested_target.version != DecompileDialect::Luau
            || !luau_inlining::validate(module, hir));
    if unproven_inlining && options.mode != GenerateMode::Permissive {
        return Err(GenerateError::UnprovenLuauInlining.into());
    }
    let names = state.require_naming()?;
    let (features, has_errors) = collect_ast_features(module);
    let unsupported = features
        .into_iter()
        .filter(|feature| !context.requested_target.supports_feature(*feature))
        .collect::<Vec<_>>();
    let diagnostic = has_errors || !unsupported.is_empty() || unproven_inlining;
    let generated = {
        let emitter = Emitter {
            number_is_f32,
            names: NameResolver::new(names),
            target: context.requested_target,
            options,
        };
        let mut doc = emitter.emit_module(module)?;
        if required_inlining && !unproven_inlining {
            doc = Doc::concat([Doc::text("--!optimize 2"), Doc::line(), doc]);
        }
        if diagnostic {
            let features = format_ast_features(&unsupported);
            let mut reason = match (unsupported.is_empty(), has_errors) {
                (false, true) => format!("unsupported {features} and recovery errors"),
                (false, false) => format!("unsupported {features}"),
                (true, true) => "recovery errors".to_owned(),
                (true, false) => String::new(),
            };
            if unproven_inlining {
                if !reason.is_empty() {
                    reason.push_str(" and ");
                }
                reason.push_str("unproven Luau inline compiler contract");
            }
            doc = Doc::concat([
                Doc::text(format!(
                    "-- [unluac error] diagnostic pseudocode: {reason}; output may not recompile or preserve behavior"
                )),
                Doc::line(),
                Doc::line(),
                doc,
            ]);
        }
        GeneratedChunk {
            dialect: context.requested_target.version,
            kind: if diagnostic {
                GeneratedChunkKind::DiagnosticPseudocode
            } else {
                GeneratedChunkKind::Source
            },
            source: render_doc(&doc, options),
        }
    };
    state.generated = Some(generated);
    Ok(())
}

fn format_ast_features(features: &[AstFeature]) -> String {
    features
        .iter()
        .map(|feature| <&'static str>::from(*feature))
        .collect::<Vec<_>>()
        .join(", ")
}

struct Emitter<'a> {
    /// 数字模型来自原 chunk 的 header，与可关闭的展示 metadata 无关。
    number_is_f32: bool,
    names: NameResolver<'a>,
    target: AstTargetDialect,
    options: &'a GenerateOptions,
}

impl<'a> Emitter<'a> {
    fn allows_feature(&self, feature: AstFeature) -> bool {
        self.target.supports_feature(feature)
            || (self.options.mode == GenerateMode::Permissive && feature == AstFeature::GotoLabel)
    }

    fn emit_module(&self, module: &AstModule) -> Result<Doc, GenerateError> {
        let body = self.emit_block(&module.body, module.entry_function)?;
        let Some(header) = self.emit_chunk_comment() else {
            return Ok(body);
        };

        if module.body.stmts.is_empty() {
            return Ok(header);
        }

        Ok(Doc::concat([header, Doc::line(), Doc::line(), body]))
    }

    fn emit_block(&self, block: &AstBlock, function: HirProtoRef) -> Result<Doc, GenerateError> {
        let mut docs = block
            .stmts
            .iter()
            .map(|stmt| self.emit_stmt(stmt, function));
        let Some(first) = docs.next().transpose()? else {
            return Ok(Doc::concat([]));
        };

        let mut parts = vec![first];
        for (index, doc) in docs.enumerate() {
            let doc = doc?;
            parts.push(self.emit_stmt_separator(&block.stmts[index], &block.stmts[index + 1]));
            parts.push(doc);
        }
        Ok(Doc::concat(parts))
    }

    fn emit_chunk_comment(&self) -> Option<Doc> {
        if !self.options.comment {
            return None;
        }
        // Branded output header; the dialect/encoding lines are intentionally
        // omitted for the public release.
        let comments = vec![
            Doc::text("-- decompiled by @WalsyanVexler"),
            Doc::text("-- Channel @YARGI_LEAKS"),
        ];
        Some(Doc::join(comments, Doc::line()))
    }

    fn emit_function_comment(&self, function: HirProtoRef) -> Option<Doc> {
        // Deliberately suppressed: the per-function debug comment exposes source
        // paths/line ranges and bloats the output. The chunk header above is the
        // only comment the decompiler emits.
        let _ = function;
        None
    }

    fn emit_stmt_separator(&self, prev: &crate::ast::AstStmt, next: &crate::ast::AstStmt) -> Doc {
        if stmt_can_absorb_call_suffix(prev) && stmt_starts_with_parenthesis(next) {
            Doc::concat([Doc::text(";"), Doc::line()])
        } else if is_function_stmt(prev) || is_function_stmt(next) {
            Doc::concat([Doc::line(), Doc::line()])
        } else {
            Doc::line()
        }
    }
}

fn is_function_stmt(stmt: &crate::ast::AstStmt) -> bool {
    matches!(
        stmt,
        crate::ast::AstStmt::FunctionDecl(_) | crate::ast::AstStmt::LocalFunctionDecl(_)
    )
}

fn stmt_can_absorb_call_suffix(stmt: &crate::ast::AstStmt) -> bool {
    match stmt {
        crate::ast::AstStmt::LocalDecl(decl) => !decl.values.is_empty(),
        crate::ast::AstStmt::GlobalDecl(decl) => !decl.values.is_empty(),
        crate::ast::AstStmt::Assign(_) | crate::ast::AstStmt::CallStmt(_) => true,
        crate::ast::AstStmt::Return(ret) => !ret.values.is_empty(),
        // repeat 以 until 表达式结束，下一行的括号仍可能成为其调用后缀。
        crate::ast::AstStmt::Repeat(_) => true,
        _ => false,
    }
}

fn stmt_starts_with_parenthesis(stmt: &crate::ast::AstStmt) -> bool {
    match stmt {
        crate::ast::AstStmt::CallStmt(call) => match &call.call {
            crate::ast::AstCallKind::Call(call) => {
                prefix_expr_starts_with_parenthesis(&call.callee)
            }
            crate::ast::AstCallKind::MethodCall(call) => {
                prefix_expr_starts_with_parenthesis(&call.receiver)
            }
        },
        // 左值的首个前缀也可能以括号开头；换行不能阻止它接到上一条 CALL 上。
        crate::ast::AstStmt::Assign(assign) => match assign.targets.first() {
            Some(crate::ast::AstLValue::FieldAccess(access)) => {
                prefix_expr_starts_with_parenthesis(&access.base)
            }
            Some(crate::ast::AstLValue::IndexAccess(access)) => {
                prefix_expr_starts_with_parenthesis(&access.base)
            }
            _ => false,
        },
        _ => false,
    }
}

fn prefix_expr_starts_with_parenthesis(expr: &crate::ast::AstExpr) -> bool {
    match expr {
        crate::ast::AstExpr::Var(_) => false,
        crate::ast::AstExpr::FieldAccess(access) => {
            prefix_expr_starts_with_parenthesis(&access.base)
        }
        crate::ast::AstExpr::IndexAccess(access) => {
            prefix_expr_starts_with_parenthesis(&access.base)
        }
        crate::ast::AstExpr::Call(call) => prefix_expr_starts_with_parenthesis(&call.callee),
        crate::ast::AstExpr::MethodCall(call) => {
            prefix_expr_starts_with_parenthesis(&call.receiver)
        }
        _ => true,
    }
}

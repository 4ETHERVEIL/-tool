//! å°† HIR å·²æ¢å¤çš„æŽ§åˆ¶ç»“æž„ã€ç»‘å®šå’Œå€¼åŒ…é™ä½Žä¸ºç›®æ ‡æ–¹è¨€ ASTã€‚
//!
//! æ¶ˆè´¹ HIR çš„é€€å‡ºè¦æ±‚ä¸Ž provenanceï¼Œç»„ç»‡è¯­æ³•æ¨¡å¼å’Œé€èŠ‚ç‚¹ loweringï¼›
//! æŽ§åˆ¶æµæ¢å¤ã€å¤šå€¼è¯­ä¹‰ä¸Žç”Ÿå‘½å‘¨æœŸè¯æ˜Žç”± HIR æŒæœ‰ã€‚

mod analysis;
mod exprs;
mod patterns;
mod proto_bodies;

use crate::decompile::{DecompileContext, DecompileError, DecompileState};
use crate::generate::GenerateMode;
use crate::hir::{
    HirBlock, HirClosureExpr, HirControlFlowFeature, HirExitRequirement, HirGenericFor,
    HirGlobalDecl, HirModule, HirStmt, TempId,
};

use self::analysis::block_has_continue;
use self::exprs::PackLoweringContext;
use super::common::{
    AstAssign, AstBinaryExpr, AstBinaryOpKind, AstBindingRef, AstBlock, AstCallExpr, AstCallStmt,
    AstExpr, AstFieldAccess, AstGenericFor, AstGlobalAttr, AstGlobalBinding, AstGlobalBindingTarget,
    AstGlobalDecl, AstGlobalName, AstGoto, AstIf, AstIndexAccess, AstLValue, AstLabel, AstLabelId,
    AstLocalAttr, AstLocalBinding, AstLocalDecl, AstSyntheticLocalId,
    AstLocalFunctionDecl, AstLocalOrigin, AstModule, AstNameRef, AstNumericFor, AstRepeat,
    AstReturn, AstRewriteAuthority, AstStmt, AstTargetDialect, AstWhile,
};
use super::error::AstLowerError;

/// å¯¹å¤–çš„ AST lowering å…¥å£ã€‚
pub fn lower_ast(
    module: &HirModule,
    target: AstTargetDialect,
    mode: GenerateMode,
) -> Result<AstModule, AstLowerError> {
    let exit_diagnostics = collect_exit_diagnostics(module, target);
    if mode == GenerateMode::Strict
        && let Some(diagnostic) = exit_diagnostics.first()
    {
        return Err(exit_diagnostic_error(*diagnostic, target.version));
    }
    let lowering_target = match mode {
        GenerateMode::Strict => target,
        GenerateMode::Permissive => AstTargetDialect::diagnostic_for_lowering(target.version),
    };
    let mut lowerer = AstLowerer::new(module, lowering_target, mode);
    let mut ast = lowerer.lower_module()?;
    if !exit_diagnostics.is_empty() {
        ast.body.stmts.insert(
            0,
            AstStmt::Error(format_exit_diagnostics(&exit_diagnostics)),
        );
    }
    Ok(ast)
}

/// ä½¿ç”¨è¯·æ±‚æ–¹è¨€çš„çœŸå®žè¯­æ³•èƒ½åŠ›æ‰§è¡Œ AST loweringã€‚
///
pub(crate) fn lower_ast_for_generate(
    state: &mut DecompileState,
    context: &DecompileContext<'_>,
) -> Result<(), DecompileError> {
    let hir = state.require_hir()?;
    let ast = lower_ast(hir, context.requested_target, context.options.generate.mode)?;
    state.ast = Some(ast);
    Ok(())
}

fn exit_diagnostic_error(
    diagnostic: HirExitRequirement,
    dialect: crate::ast::DecompileDialect,
) -> AstLowerError {
    match diagnostic {
        HirExitRequirement::RequiredControlFlow { feature, .. } => {
            AstLowerError::UnsupportedFeature {
                dialect,
                feature: control_flow_feature_name(feature),
                context: "HIR exit diagnostics",
            }
        }
        HirExitRequirement::UnresolvedValue {
            source_proto,
            phi,
            block,
            register,
        } => AstLowerError::UnresolvedHirValue {
            proto: source_proto,
            phi,
            block,
            register,
        },
    }
}

fn collect_exit_diagnostics(
    module: &HirModule,
    target: AstTargetDialect,
) -> Vec<HirExitRequirement> {
    module
        .protos
        .iter()
        .flat_map(|proto| proto.exit_requirements.iter().copied())
        .filter(|requirement| match requirement {
            HirExitRequirement::RequiredControlFlow { feature, .. } => {
                !supports_control_flow_feature(target, *feature)
            }
            HirExitRequirement::UnresolvedValue { .. } => true,
        })
        .collect()
}

fn format_exit_diagnostics(diagnostics: &[HirExitRequirement]) -> String {
    let details = diagnostics
        .iter()
        .map(|diagnostic| match diagnostic {
            HirExitRequirement::RequiredControlFlow {
                source_proto,
                feature,
            } => format!(
                "proto#{source_proto} requires unavailable {}",
                control_flow_feature_name(*feature)
            ),
            HirExitRequirement::UnresolvedValue {
                source_proto,
                phi,
                block,
                register,
            } => {
                format!("proto#{source_proto} unresolved phi{phi} at #{block} register r{register}")
            }
        })
        .collect::<Vec<_>>()
        .join("; ");
    format!("HIR exit diagnostics: {details}")
}

const fn control_flow_feature_name(feature: HirControlFlowFeature) -> &'static str {
    match feature {
        HirControlFlowFeature::GotoLabel => "goto/label",
        HirControlFlowFeature::ContinueStatement => "continue",
    }
}

const fn supports_control_flow_feature(
    target: AstTargetDialect,
    feature: HirControlFlowFeature,
) -> bool {
    match feature {
        HirControlFlowFeature::GotoLabel => target.caps.goto_label,
        // AST can preserve `continue` either natively or with a loop-local goto/label pair.
        HirControlFlowFeature::ContinueStatement => {
            target.caps.continue_stmt || target.caps.goto_label
        }
    }
}

struct AstLowerer<'a> {
    module: &'a HirModule,
    target: AstTargetDialect,
    generate_mode: GenerateMode,
    next_synthetic_label: usize,
    next_synthetic_local: usize,
    proto_bodies: proto_bodies::ProtoBodies,
}

impl<'a> AstLowerer<'a> {
    fn new(module: &'a HirModule, target: AstTargetDialect, generate_mode: GenerateMode) -> Self {
        Self {
            module,
            target,
            generate_mode,
            next_synthetic_label: 0,
            next_synthetic_local: 0,
            proto_bodies: proto_bodies::ProtoBodies::default(),
        }
    }

    fn should_recover_errors(&self) -> bool {
        self.generate_mode == GenerateMode::Permissive
    }

    fn lower_module(&mut self) -> Result<AstModule, AstLowerError> {
        let entry = self.module.entry.index();
        if entry >= self.module.protos.len() {
            return Err(AstLowerError::MissingChildProto {
                proto: entry,
                child: entry,
            });
        }
        let (bodies, order) = proto_bodies::ProtoBodies::prepare(self.module);
        self.proto_bodies = bodies;
        for proto in order {
            let body = self.lower_proto_body(proto);
            self.proto_bodies.insert(proto, body);
        }
        let body = self.proto_bodies.take(entry)?;
        let module = AstModule {
            next_synthetic_local: self.next_synthetic_local,
            entry_function: self.module.entry,
            body,
        };
        super::capture_scope::verify_forward_local_captures(&module)?;
        Ok(module)
    }

    /// Lower a HIR `SETLIST` batch that the constructor promotion pass could not
    /// fold. Fixed batches become plain index assignments. Batches with an
    /// expanding tail are captured with `table.pack` into a synthetic local and
    /// copied slot by slot, which keeps the exact value count (including nils).
    fn lower_table_set_list(
        &mut self,
        proto_index: usize,
        batch: &crate::hir::HirTableSetList,
    ) -> Result<(Vec<AstStmt>, usize), AstLowerError> {
        let base = self.lower_expr(proto_index, &batch.base)?;
        if batch.values.tail.is_none() {
            let mut stmts = Vec::with_capacity(batch.values.fixed.len());
            for (offset, value) in batch.values.fixed.iter().enumerate() {
                let index = AstExpr::Integer(i64::from(batch.start_index) + offset as i64);
                let target = AstLValue::IndexAccess(Box::new(AstIndexAccess {
                    preserve_index_syntax: true,
                    base: base.clone(),
                    index,
                }));
                let lowered = self.lower_expr(proto_index, value)?;
                stmts.push(AstStmt::Assign(Box::new(AstAssign {
                    luau_compound_global: false,
                    targets: vec![target],
                    values: vec![lowered],
                    initializer_merge_transaction: None,
                    method_rewrite_transaction: None,
                })));
            }
            return Ok((stmts, 1));
        }

        // Expanding tail: capture every value (fixed + tail) with table.pack.
        let mut pack_args = Vec::with_capacity(batch.values.fixed.len() + 1);
        for value in &batch.values.fixed {
            pack_args.push(self.lower_expr(proto_index, value)?);
        }
        let tail = batch
            .values
            .tail
            .as_ref()
            .expect("expanding tail was checked above")
            .as_expr();
        pack_args.push(self.lower_expr(proto_index, tail)?);

        let table_local = AstSyntheticLocalId::Ast(self.next_synthetic_local);
        self.next_synthetic_local += 1;
        let index_local = AstSyntheticLocalId::Ast(self.next_synthetic_local);
        self.next_synthetic_local += 1;
        let table_binding = AstBindingRef::SyntheticLocal(table_local);
        let index_binding = AstBindingRef::SyntheticLocal(index_local);
        let table_var = AstExpr::Var(AstNameRef::SyntheticLocal(table_local));
        let index_var = AstExpr::Var(AstNameRef::SyntheticLocal(index_local));

        let pack_call = AstExpr::Call(Box::new(AstCallExpr {
            required_luau_inlining: None,
            callee: environment_path(&["table", "pack"]),
            args: pack_args,
            method_key: None,
            callee_root_handoff: None,
            method_rewrite_transaction: None,
        }));
        let limit = AstExpr::FieldAccess(Box::new(AstFieldAccess {
            base: table_var.clone(),
            field: "n".to_owned(),
        }));
        let slot = AstExpr::IndexAccess(Box::new(AstIndexAccess {
            preserve_index_syntax: true,
            base: table_var.clone(),
            index: index_var.clone(),
        }));
        let key = AstExpr::Binary(Box::new(AstBinaryExpr {
            op: AstBinaryOpKind::Add,
            lhs: AstExpr::Integer(i64::from(batch.start_index) - 1),
            rhs: index_var.clone(),
            original_operation: false,
        }));
        let target = AstLValue::IndexAccess(Box::new(AstIndexAccess {
            preserve_index_syntax: true,
            base,
            index: key,
        }));
        let copy = AstStmt::Assign(Box::new(AstAssign {
            luau_compound_global: false,
            targets: vec![target],
            values: vec![slot],
            initializer_merge_transaction: None,
            method_rewrite_transaction: None,
        }));

        let stmts = vec![
            AstStmt::LocalDecl(Box::new(AstLocalDecl {
                bindings: vec![AstLocalBinding {
                    id: table_binding,
                    attr: AstLocalAttr::None,
                    origin: AstLocalOrigin::Recovered,
                    rewrite_authority: AstRewriteAuthority::AstOwned,
                }],
                values: vec![pack_call],
                initializer_merge_transaction: None,
                initializer_root_profile: None,
            })),
            AstStmt::NumericFor(Box::new(AstNumericFor {
                binding: index_binding,
                start: AstExpr::Integer(1),
                limit,
                step: AstExpr::Integer(1),
                body: AstBlock { stmts: vec![copy] },
            })),
        ];
        Ok((vec![AstStmt::DoBlock(Box::new(AstBlock { stmts }))], 1))
    }

    fn lower_proto_body(&mut self, proto_index: usize) -> Result<AstBlock, AstLowerError> {
        let proto =
            self.module
                .protos
                .get(proto_index)
                .ok_or(AstLowerError::MissingChildProto {
                    proto: self.module.entry.index(),
                    child: proto_index,
                })?;
        let hoisted_temps = self.proto_bodies.take_hoisted_temps(proto_index);
        let mut body = self.lower_block(proto_index, &proto.body, Some(&hoisted_temps), None)?;
        if let Some(failure) = &proto.failure {
            if !self.should_recover_errors() {
                return Err(AstLowerError::ResidualHir {
                    proto: proto_index,
                    kind: "proto recovery failure",
                });
            }
            body.stmts.insert(0, AstStmt::Error(failure.diagnostic()));
            if !proto.detached_children.is_empty() {
                body.stmts.push(AstStmt::Error(format!(
                    "proto#{} failed before child closure placement and captures were recovered; direct child protos follow as detached diagnostic functions",
                    failure.proto,
                )));
            }
            for (binding, child) in &proto.detached_children {
                let function = self.lower_function_expr(
                    proto_index,
                    &HirClosureExpr {
                        source_site: None,
                        creation: None,
                        proto: *child,
                        captures: Vec::new(),
                    },
                )?;
                body.stmts.push(AstStmt::LocalDecl(Box::new(AstLocalDecl {
                    bindings: vec![self.detached_child_diagnostic_binding(*binding)],
                    values: vec![AstExpr::FunctionExpr(Box::new(function))],
                    initializer_merge_transaction: None,
                    initializer_root_profile: None,
                })));
            }
        }
        Ok(body)
    }

    fn lower_block(
        &mut self,
        proto_index: usize,
        block: &HirBlock,
        hoisted_temps: Option<&[TempId]>,
        continue_target: Option<AstLabelId>,
    ) -> Result<AstBlock, AstLowerError> {
        let mut stmts = Vec::new();
        if let Some(hoisted_temps) = hoisted_temps {
            let temp_bindings = hoisted_temps
                .iter()
                .map(|&temp| self.lower_temp_binding(proto_index, temp))
                .collect::<Vec<_>>();
            if !temp_bindings.is_empty() {
                stmts.push(AstStmt::LocalDecl(Box::new(AstLocalDecl {
                    bindings: temp_bindings,
                    values: Vec::new(),
                    initializer_merge_transaction: None,
                    initializer_root_profile: None,
                })));
            }
        }

        let mut index = 0;
        while index < block.stmts.len() {
            match self.lower_stmts_at(proto_index, block, index, continue_target) {
                Ok((new_stmts, consumed)) => {
                    stmts.extend(new_stmts);
                    index += consumed;
                }
                Err(err) if self.should_recover_errors() => {
                    stmts.push(AstStmt::Error(err.to_string()));
                    index += 1;
                }
                Err(err) => return Err(err),
            }
        }

        Ok(AstBlock { stmts })
    }

    /// å°è¯•å¯¹ `index` ä½ç½®èµ·å§‹çš„è¯­å¥ï¼ˆä»¬ï¼‰è¿›è¡Œ loweringã€‚
    ///
    /// è¿”å›ž `(äº§å‡ºçš„ AstStmt åˆ—è¡¨, æ¶ˆè€—çš„ HIR è¯­å¥æ•°é‡)`ã€‚
    fn lower_stmts_at(
        &mut self,
        proto_index: usize,
        block: &HirBlock,
        index: usize,
        continue_target: Option<AstLabelId>,
    ) -> Result<(Vec<AstStmt>, usize), AstLowerError> {
        if let Some((stmt, consumed)) =
            self.try_lower_close_decl(proto_index, &block.stmts, index)?
        {
            return Ok((vec![stmt], consumed));
        }

        match &block.stmts[index] {
            HirStmt::LocalDecl(local_decl) => {
                let recursive = matches!(
                    (local_decl.bindings.as_slice(), local_decl.values.fixed.as_slice(), &local_decl.values.tail),
                    ([binding], [crate::hir::HirExpr::Closure(closure)], None)
                        if closure.captures.iter().any(|capture|
                              capture.binding == crate::hir::HirBinding::Local(*binding))
                );
                let mut lowered = self.lower_local_decl(proto_index, local_decl)?;
                let stmt = if recursive {
                    // è‡ªæ•èŽ·å¿…é¡»åœ¨åˆå§‹åŒ–å‰è¿›å…¥è¯æ³•åŸŸï¼›æŒ‰å€¼è‡ªæ•èŽ·çš„ç‹¬ç«‹ç»“æžœèº«ä»½ç”±
                    // HIR åˆ†é…ï¼Œä¸ä¼šæŽ¥æ”¶åŽŸæ§½çš„åŽç»­å†™å…¥ã€‚è¿™é‡Œæ˜¯å¿…éœ€çš„æºç è¯­ä¹‰ï¼Œ
                    // ä¸ä¾èµ–å¯é€‰ function-sugarï¼Œä¹Ÿä¸å— binding çš„é‡å†™æƒé™å½±å“ã€‚
                    let binding = lowered.bindings.pop().expect("single recursive binding");
                    let AstExpr::FunctionExpr(function) =
                        lowered.values.pop().expect("recursive closure")
                    else {
                        unreachable!("HIR closure lowers to a function expression");
                    };
                    AstStmt::LocalFunctionDecl(Box::new(AstLocalFunctionDecl {
                        name: binding.id,
                        origin: binding.origin,
                        rewrite_authority: binding.rewrite_authority,
                        func: *function,
                    }))
                } else {
                    AstStmt::LocalDecl(Box::new(lowered))
                };
                Ok((vec![stmt], 1))
            }
            HirStmt::GlobalDecl(global_decl) => Ok((
                vec![AstStmt::GlobalDecl(Box::new(
                    self.lower_hir_global_decl(proto_index, global_decl)?,
                ))],
                1,
            )),
            HirStmt::Assign(assign) => Ok((self.lower_assign(proto_index, assign)?, 1)),
            HirStmt::LocalRootRelease(local) => Ok((
                vec![AstStmt::Assign(Box::new(AstAssign {
                    targets: vec![AstLValue::Name(AstNameRef::Local(*local))],
                    values: vec![AstExpr::Nil],
                    initializer_merge_transaction: None,
                    luau_compound_global: false,
                    method_rewrite_transaction: None,
                }))],
                1,
            )),
            HirStmt::TableSetList(batch) => {
                self.lower_table_set_list(proto_index, batch)
            }
            HirStmt::ErrNil(_) => {
                Err(AstLowerError::InvalidGlobalDeclPattern { proto: proto_index })
            }
            HirStmt::ToBeClosed(_) => Err(AstLowerError::InvalidToBeClosed {
                proto: proto_index,
                reason: "standalone to-be-closed has no attachable declaration",
            }),
            HirStmt::Close(_) => Err(AstLowerError::UnsupportedClose { proto: proto_index }),
            HirStmt::CallStmt(call_stmt) => Ok((
                vec![AstStmt::CallStmt(Box::new(AstCallStmt {
                    call: self.lower_call(proto_index, &call_stmt.call)?,
                }))],
                1,
            )),
            HirStmt::Return(ret) => Ok((
                vec![AstStmt::Return(Box::new(AstReturn {
                    values: self.lower_value_pack(
                        proto_index,
                        &ret.values,
                        PackLoweringContext::Ordinary,
                    )?,
                }))],
                1,
            )),
            HirStmt::If(if_stmt) => Ok((
                vec![AstStmt::If(Box::new(AstIf {
                    cond: self.lower_expr(proto_index, &if_stmt.cond)?,
                    preserves_empty_test: if_stmt.preserves_empty_test,
                    preserves_arm_order: if_stmt.preserves_arm_order,
                    then_block: self.lower_block(
                        proto_index,
                        &if_stmt.then_block,
                        None,
                        continue_target,
                    )?,
                    else_block: if_stmt
                        .else_block
                        .as_ref()
                        .map(|else_block| {
                            self.lower_block(proto_index, else_block, None, continue_target)
                        })
                        .transpose()?,
                }))],
                1,
            )),
            HirStmt::While(while_stmt) => {
                let loop_continue = self.loop_continue_label_if_needed(&while_stmt.body);
                let mut body = self.lower_block(
                    proto_index,
                    &while_stmt.body,
                    None,
                    loop_continue.or(continue_target),
                )?;
                if let Some(label) = loop_continue {
                    body.stmts
                        .push(AstStmt::Label(Box::new(AstLabel { id: label })));
                }
                Ok((
                    vec![AstStmt::While(Box::new(AstWhile {
                        cond: self.lower_expr(proto_index, &while_stmt.cond)?,
                        body,
                    }))],
                    1,
                ))
            }
            HirStmt::Repeat(repeat_stmt) => {
                let loop_continue = self.loop_continue_label_if_needed(&repeat_stmt.body);
                let mut body = self.lower_block(
                    proto_index,
                    &repeat_stmt.body,
                    None,
                    loop_continue.or(continue_target),
                )?;
                if let Some(label) = loop_continue {
                    body.stmts
                        .push(AstStmt::Label(Box::new(AstLabel { id: label })));
                }
                Ok((
                    vec![AstStmt::Repeat(Box::new(AstRepeat {
                        body,
                        cond: self.lower_expr(proto_index, &repeat_stmt.cond)?,
                        preserves_condition: repeat_stmt.preserves_condition,
                        lifetime: repeat_stmt.lifetime.clone(),
                    }))],
                    1,
                ))
            }
            HirStmt::NumericFor(numeric_for) => {
                let loop_continue = self.loop_continue_label_if_needed(&numeric_for.body);
                let mut body = self.lower_block(
                    proto_index,
                    &numeric_for.body,
                    None,
                    loop_continue.or(continue_target),
                )?;
                if let Some(label) = loop_continue {
                    body.stmts
                        .push(AstStmt::Label(Box::new(AstLabel { id: label })));
                }
                Ok((
                    vec![AstStmt::NumericFor(Box::new(AstNumericFor {
                        binding: AstBindingRef::Local(numeric_for.binding),
                        start: self.lower_expr(proto_index, &numeric_for.start)?,
                        limit: self.lower_expr(proto_index, &numeric_for.limit)?,
                        step: self.lower_expr(proto_index, &numeric_for.step)?,
                        body,
                    }))],
                    1,
                ))
            }
            HirStmt::GenericFor(generic_for) => Ok((
                vec![self.lower_generic_for_stmt(proto_index, generic_for, continue_target)?],
                1,
            )),
            HirStmt::Break => Ok((vec![AstStmt::Break], 1)),
            HirStmt::Continue => {
                if self.target.caps.continue_stmt {
                    Ok((vec![AstStmt::Continue], 1))
                } else if let Some(label) = continue_target {
                    if !self.target.caps.goto_label {
                        return Err(AstLowerError::UnsupportedFeature {
                            dialect: self.target.version,
                            feature: "continue",
                            context: "continue statement",
                        });
                    }
                    Ok((vec![AstStmt::Goto(Box::new(AstGoto { target: label }))], 1))
                } else {
                    Err(AstLowerError::UnsupportedFeature {
                        dialect: self.target.version,
                        feature: "continue",
                        context: "continue statement",
                    })
                }
            }
            HirStmt::Goto(goto_stmt) => {
                if !self.target.caps.goto_label {
                    return Err(AstLowerError::UnsupportedFeature {
                        dialect: self.target.version,
                        feature: "goto",
                        context: "goto statement",
                    });
                }
                Ok((
                    vec![AstStmt::Goto(Box::new(AstGoto {
                        target: goto_stmt.target.into(),
                    }))],
                    1,
                ))
            }
            HirStmt::Label(label) => {
                if !self.target.caps.goto_label {
                    return Err(AstLowerError::UnsupportedFeature {
                        dialect: self.target.version,
                        feature: "label",
                        context: "label statement",
                    });
                }
                Ok((
                    vec![AstStmt::Label(Box::new(AstLabel {
                        id: label.id.into(),
                    }))],
                    1,
                ))
            }
            HirStmt::Block(inner) => Ok((
                vec![AstStmt::DoBlock(Box::new(self.lower_block(
                    proto_index,
                    inner,
                    None,
                    continue_target,
                )?))],
                1,
            )),
        }
    }

    fn lower_hir_global_decl(
        &mut self,
        proto_index: usize,
        global_decl: &HirGlobalDecl,
    ) -> Result<AstGlobalDecl, AstLowerError> {
        if global_decl.pending_target_preparations {
            // å€™é€‰æ‹’ç»[ProofIncomplete]ï¼šåè®®å·²é…å¯¹ä¸ä»£è¡¨å®½ç›®æ ‡å¿«ç…§å·²å®Œæˆæºç å¸§è¯æ˜Žã€‚
            return Err(AstLowerError::ResidualHir {
                proto: proto_index,
                kind: "global-target-preparation",
            });
        }
        if !self.target.caps.global_decl {
            return Err(AstLowerError::UnsupportedFeature {
                dialect: self.target.version,
                feature: "global",
                context: "global declaration",
            });
        }
        let bindings = global_decl
            .names
            .iter()
            .map(|key| {
                let name = key
                    .as_utf8()
                    .filter(|name| self.target.version.is_identifier_name(name));
                name.map(|text| AstGlobalBinding {
                    target: AstGlobalBindingTarget::Name(AstGlobalName {
                        text: text.to_owned(),
                    }),
                    attr: AstGlobalAttr::None,
                })
                .ok_or_else(|| AstLowerError::InvalidGlobalDeclName {
                    proto: proto_index,
                    dialect: self.target.version,
                    name: key.debug_literal(),
                })
            })
            .collect::<Result<Vec<_>, _>>()?;
        Ok(AstGlobalDecl {
            bindings,
            values: self.lower_value_pack(
                proto_index,
                &global_decl.values,
                PackLoweringContext::TargetCounted(global_decl.names.len()),
            )?,
        })
    }

    fn lower_generic_for_stmt(
        &mut self,
        proto_index: usize,
        generic_for: &HirGenericFor,
        continue_target: Option<AstLabelId>,
    ) -> Result<AstStmt, AstLowerError> {
        let loop_continue = self.loop_continue_label_if_needed(&generic_for.body);
        let mut body = self.lower_block(
            proto_index,
            &generic_for.body,
            None,
            loop_continue.or(continue_target),
        )?;
        if let Some(label) = loop_continue {
            body.stmts
                .push(AstStmt::Label(Box::new(AstLabel { id: label })));
        }
        Ok(AstStmt::GenericFor(Box::new(AstGenericFor {
            bindings: generic_for
                .bindings
                .iter()
                .copied()
                .map(AstBindingRef::Local)
                .collect(),
            iterator: self.lower_value_pack(
                proto_index,
                &generic_for.iterator,
                PackLoweringContext::Ordinary,
            )?,
            body,
        })))
    }

    fn loop_continue_label_if_needed(&mut self, body: &HirBlock) -> Option<AstLabelId> {
        if self.target.caps.continue_stmt
            || !self.target.caps.goto_label
            || !block_has_continue(body)
        {
            None
        } else {
            let label = AstLabelId::Synthetic(self.next_synthetic_label);
            self.next_synthetic_label += 1;
            Some(label)
        }
    }

    fn lower_local_binding(
        &self,
        proto_index: usize,
        binding: crate::hir::LocalId,
        attr: AstLocalAttr,
    ) -> AstLocalBinding {
        let proto = &self.module.protos[proto_index];
        let debug_hinted = proto
            .local_debug_hints
            .get(binding.index())
            .is_some_and(|hint| hint.is_some());
        let physical_root = proto.physical_root_locals.contains(&binding);
        let origin = if debug_hinted && physical_root {
            AstLocalOrigin::DebugHintedPhysicalRoot
        } else if physical_root {
            AstLocalOrigin::PhysicalRoot
        } else if debug_hinted {
            AstLocalOrigin::DebugHinted
        } else {
            AstLocalOrigin::Recovered
        };
        AstLocalBinding {
            id: AstBindingRef::Local(binding),
            attr,
            origin,
            rewrite_authority: AstRewriteAuthority::Hir(
                proto.inline_dispositions.local(binding).clone(),
            ),
        }
    }

    fn lower_temp_binding(&self, proto_index: usize, temp: TempId) -> AstLocalBinding {
        let proto = &self.module.protos[proto_index];
        let debug_hinted = proto
            .temp_debug_locals
            .get(temp.index())
            .is_some_and(|hint| hint.is_some());
        let physical_root = proto.physical_root_temps.contains(&temp);
        let origin = if debug_hinted && physical_root {
            AstLocalOrigin::DebugHintedPhysicalRoot
        } else if physical_root {
            AstLocalOrigin::PhysicalRoot
        } else if debug_hinted {
            AstLocalOrigin::DebugHinted
        } else {
            AstLocalOrigin::Recovered
        };
        AstLocalBinding {
            id: AstBindingRef::Temp(temp),
            attr: AstLocalAttr::None,
            origin,
            rewrite_authority: AstRewriteAuthority::Hir(
                proto.inline_dispositions.temp(temp).clone(),
            ),
        }
    }

    /// ä¸ºå¤±è´¥ proto çš„ detached child æž„é€ ä»…ç”¨äºŽè¯Šæ–­ä¼ªæºç çš„ synthetic bindingã€‚
    ///
    /// æˆåŠŸé™ä½Žçš„ HIR binding å¿…é¡»èµ° `lower_local_binding` / `lower_temp_binding`ï¼Œ
    /// ä»¥å…è¿™é‡Œæ•…æ„ä¸ºç©ºçš„ provenance ä¸Ž rewrite authority è¦†ç›–å‰å±‚ç»“è®ºã€‚
    fn detached_child_diagnostic_binding(&self, binding: crate::hir::LocalId) -> AstLocalBinding {
        AstLocalBinding {
            id: AstBindingRef::Local(binding),
            attr: AstLocalAttr::None,
            origin: AstLocalOrigin::Recovered,
            rewrite_authority: AstRewriteAuthority::Hir(Default::default()),
        }
    }
}

/// Build a `_ENV.<a>.<b>...` expression for a standard library path.
fn environment_path(parts: &[&str]) -> AstExpr {
    let mut expr = AstExpr::Var(AstNameRef::Environment);
    for part in parts {
        expr = AstExpr::IndexAccess(Box::new(AstIndexAccess {
            preserve_index_syntax: true,
            base: expr,
            index: AstExpr::String(crate::LuaString::from_bytes(part.as_bytes().to_vec())),
        }));
    }
    expr
}


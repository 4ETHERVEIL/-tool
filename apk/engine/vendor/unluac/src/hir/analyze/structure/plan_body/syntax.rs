//! æ¶ˆè´¹å¾ªçŽ¯è¯­æ³•åˆ†åŒºã€å€¼é˜¶æ®µä¸Žå¹¶è¡Œå¤åˆ¶ï¼›ä¾èµ– loop payload å’Œå—è®¡åˆ’ï¼Œä¸è´Ÿè´£æ™®é€šåŒºåŸŸéåŽ†ã€‚

use super::*;

impl<'a, 'b> PlanBodyLowerer<'a, 'b> {
    pub(super) fn lower_syntax_region_prefix(
        &mut self,
        owner: RegionId,
        region: RegionId,
        skipped: Option<InstrRef>,
    ) -> Result<PlannedBlock, HirLowerError> {
        let mut stmts = PlannedBlock::new();
        let mut pending = vec![region];
        while let Some(region) = pending.pop() {
            match self.lowering.structure.plan().region(region) {
                Some(RegionPlan::Block { block, .. }) => {
                    stmts.append(self.lower_syntax_block_prefix(owner, *block, skipped)?);
                }
                Some(RegionPlan::Sequence { children, .. }) => {
                    pending.extend(children.iter().rev().copied());
                }
                Some(
                    RegionPlan::Branch { .. }
                    | RegionPlan::ValueDecision { .. }
                    | RegionPlan::Loop { .. }
                    | RegionPlan::Unstructured { .. },
                ) => {
                    return self
                        .invalid_region(owner, "loop syntax partition is not a plain sequence");
                }
                None => {
                    return Err(HirLowerError::MissingPlanRegion {
                        proto: self.proto.index(),
                        region: region.index(),
                    });
                }
            }
        }
        Ok(stmts)
    }

    pub(super) fn consume_syntax_region(
        &mut self,
        owner: RegionId,
        region: RegionId,
    ) -> Result<PlannedBlock, HirLowerError> {
        let mut labels = PlannedBlock::new();
        let mut pending = vec![region];
        while let Some(region) = pending.pop() {
            match self.lowering.structure.plan().region(region) {
                Some(RegionPlan::Block { block, .. }) => {
                    if self
                        .lowering
                        .structure
                        .plan()
                        .label_for_block(*block)
                        .is_some()
                    {
                        self.emit_label(
                            *block,
                            crate::structure::LabelPlacement::BeforeBlock,
                            &mut labels,
                        )?;
                    }
                    self.consume_syntax_block(owner, *block, None)?;
                }
                Some(RegionPlan::Sequence { children, .. }) => {
                    pending.extend(children.iter().rev().copied());
                }
                Some(
                    RegionPlan::Branch { .. }
                    | RegionPlan::ValueDecision { .. }
                    | RegionPlan::Loop { .. }
                    | RegionPlan::Unstructured { .. },
                ) => {
                    return self
                        .invalid_region(owner, "loop syntax partition is not a plain sequence");
                }
                None => {
                    return Err(HirLowerError::MissingPlanRegion {
                        proto: self.proto.index(),
                        region: region.index(),
                    });
                }
            }
        }
        Ok(labels)
    }

    pub(super) fn consume_syntax_block(
        &mut self,
        owner: RegionId,
        block: BlockRef,
        _skipped: Option<InstrRef>,
    ) -> Result<(), HirLowerError> {
        if self
            .lowering
            .structure
            .plan()
            .phis_in_block(block)
            .iter()
            .any(|phi| {
                self.lowering
                    .structure
                    .plan()
                    .phi_plan(*phi)
                    .is_some_and(|phi| phi.has_unresolved())
            })
        {
            return self.invalid_region(owner, "loop syntax block owns unresolved values");
        }
        #[cfg(debug_assertions)]
        self.mark_block_emitted(
            owner,
            block,
            "plan consumes one loop syntax block more than once",
        )?;
        Ok(())
    }

    pub(super) fn lower_syntax_block_prefix(
        &mut self,
        owner: RegionId,
        block: BlockRef,
        skipped: Option<InstrRef>,
    ) -> Result<PlannedBlock, HirLowerError> {
        #[cfg(debug_assertions)]
        self.mark_block_emitted(
            owner,
            block,
            "plan emits one loop syntax block more than once",
        )?;
        let mut stmts = PlannedBlock::new();
        let terminator = self.block_terminator(owner, block)?.clone();
        let end = terminator
            .kind
            .instr()
            .map_or(terminator.instrs.end(), InstrRef::index);
        let start = self.lower_block_entry(
            owner,
            block,
            terminator.instrs.start.index(),
            end,
            &mut stmts,
        )?;
        for index in start..end {
            let instr_ref = InstrRef(index);
            let lowered = if skipped != Some(instr_ref) {
                self.lower_planned_regular(owner, block, instr_ref)?
            } else {
                Vec::new()
            };
            self.emit_scoped_instr(owner, index, lowered, &mut stmts)?;
            self.end_lexical_scopes(index + 1, &mut stmts);
        }
        Ok(stmts)
    }

    pub(super) fn lower_loop_value_phase(
        &self,
        owner: RegionId,
        phase: LoopValuePhase,
    ) -> Result<Vec<HirStmt>, HirLowerError> {
        let mut stmts = Vec::new();
        let plan_id = match self.lowering.structure.plan().region(owner) {
            Some(RegionPlan::Loop { plan, .. }) => *plan,
            _ => return self.invalid_region(owner, "loop value action owner is not a loop"),
        };
        let actions = self
            .lowering
            .structure
            .plan()
            .loop_value_actions(plan_id)
            .ok_or(HirLowerError::InvalidPlanRegion {
                proto: self.proto.index(),
                region: owner.index(),
                detail: "loop payload has no finalized value actions",
            })?;
        for batch in actions.batches.iter().filter(|batch| batch.phase == phase) {
            stmts.extend(self.lower_loop_value_batch(owner, batch)?);
        }
        Ok(stmts)
    }

    pub(super) fn lower_loop_value_batch(
        &self,
        owner: RegionId,
        batch: &crate::structure::LoopValueActionBatch,
    ) -> Result<Vec<HirStmt>, HirLowerError> {
        let assignments = batch
            .writes
            .iter()
            .map(|write| {
                Ok((
                    write.target,
                    self.lower_loop_value_source(owner, write.source)?,
                ))
            })
            .collect::<Result<Vec<_>, HirLowerError>>()?;
        self.copy_assignments(owner, assignments)
    }

    pub(super) fn lower_loop_value_source(
        &self,
        owner: RegionId,
        source: LoopValueSource,
    ) -> Result<HirExpr, HirLowerError> {
        Ok(match source {
            LoopValueSource::Ssa(value) => self.ssa_expr(owner, value)?,
            LoopValueSource::Binding(reg) => self
                .binding_local_for_reg(owner, reg)
                .map(HirExpr::LocalRef)
                .ok_or(HirLowerError::InvalidPlanRegion {
                    proto: self.proto.index(),
                    region: owner.index(),
                    detail: "loop action binding lost its selected local",
                })?,
            LoopValueSource::Carried(phi) => self.ssa_expr(owner, SsaValue::Phi(phi))?,
        })
    }

    pub(super) fn copy_assignments(
        &self,
        owner: RegionId,
        copies: Vec<(PhiId, HirExpr)>,
    ) -> Result<Vec<HirStmt>, HirLowerError> {
        if copies.is_empty() {
            return Ok(Vec::new());
        }
        let mut targets = Vec::with_capacity(copies.len());
        let mut values = Vec::with_capacity(copies.len());
        for (phi, value) in copies {
            // å·²æ¶ˆè´¹çš„ for åè®®æŠŠè¯¥ phi çš„è¯»å–æŠ•å½±åˆ°è¯­æ³• bindingï¼›åŒå€¼
            // BodyPrologue åŠ¨ä½œä¹Ÿç”±å®ƒæä¾›ã€‚ä¸èƒ½ç»•å›ž phi_temps å†äº§ç”Ÿä¸€ä¸ªå¸¦ debug
            // åå­—çš„æ— äººè¯»å–å‰¯æœ¬ï¼Œå¦åˆ™æ¯æ¬¡å†ç¼–è¯‘éƒ½æ–°å¢ž index2ã€‚è¿™é‡Œåªçœç•¥åˆæˆ
            // phase/edge copyï¼ŒåŽŸæŒ‡ä»¤çš„æ•°ç»„ buffer MOVE ä»ç”± instr lowering ä¿ç•™ã€‚
            if matches!(self.lowering.bindings.expr_for_phi(phi),
                HirExpr::LocalRef(local) if value == HirExpr::LocalRef(local))
            {
                continue;
            }
            let target = self
                .lowering
                .bindings
                .phi_temps
                .get(phi.index())
                .copied()
                .ok_or(HirLowerError::InvalidPlanRegion {
                    proto: self.proto.index(),
                    region: owner.index(),
                    detail: "phi copy target has no HIR temp binding",
                })?;
            targets.push(self.lowering.bindings.lvalue_for_temp(target));
            values.push(value);
        }
        Ok(copy_assignment_stmt(targets, values).into_iter().collect())
    }
}


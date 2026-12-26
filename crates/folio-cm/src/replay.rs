//! Plays a stored op log (`draft_ops`, oldest first) through folio-core: the check that
//! CM's history gives the same Draft on the new model. The log is what happened, so the old
//! returns to a Draft in it («undo» of an auto-accept, «back») play with no look at the time.

use folio_core::Policy;

use crate::wire::{AnalystOp, DraftOp};
use crate::{CmDraft, CmError, KeptPlan, POLICY};

/// Why a log did not replay.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum ReplayError {
    #[error("op {seq} was refused: {error}")]
    Refused { seq: u64, error: CmError },
    #[error("op {seq}: unknown daemon step {step}")]
    UnknownStep { seq: u64, step: String },
    #[error("op {seq}: the step {step} did not happen the same way")]
    Differs { seq: u64, step: String },
}

/// Plays a log: each op with its time, in log order. A log with changes of the person after
/// Accept is refused; [`replay_by`] takes the host's rules.
pub fn replay<P: KeptPlan + Clone>(
    request: u64,
    log: impl IntoIterator<Item = (DraftOp<P>, i64)>,
) -> Result<CmDraft<P>, ReplayError> {
    replay_by(request, log, &POLICY)
}

/// [`replay`] by the rules the host has for the person's ops ([`CmDraft::apply_person_on`]).
pub fn replay_by<P: KeptPlan + Clone>(
    request: u64,
    log: impl IntoIterator<Item = (DraftOp<P>, i64)>,
    policy: &Policy,
) -> Result<CmDraft<P>, ReplayError> {
    let mut d = CmDraft::new(request);
    let mut accepted_at = None;
    for (i, (op, at)) in log.into_iter().enumerate() {
        let seq = i as u64 + 1;
        let refused = |error| ReplayError::Refused { seq, error };
        let differs = |step: &str| ReplayError::Differs {
            seq,
            step: step.to_string(),
        };
        match op {
            DraftOp::Person(p) => d.apply_person_on(&p, None, policy).map(drop).map_err(refused)?,
            // An Analyst add on an accepted Draft is the question of decision 531.
            DraftOp::Analyst(AnalystOp::Add { after, block }) if d.accepted() => d
                .reopen_for_question(false, after.as_deref(), &block)
                .map_err(refused)?,
            DraftOp::Analyst(a) => d.apply_analyst(&a).map_err(refused)?,
            DraftOp::Daemon { step } => match step.as_str() {
                "accept" => {
                    d.accept(at).map_err(refused)?;
                    accepted_at = Some(at);
                }
                "auto_accept" => {
                    if !d.try_auto_accept(at) {
                        return Err(differs(&step));
                    }
                    accepted_at = Some(at);
                }
                // Only an auto-accept was ever undone.
                "undo" if d.accepted() && !d.lifecycle.auto => return Err(differs(&step)),
                "undo" | "back" => d.replay_return().map_err(refused)?,
                "repair" => {
                    if !d.repair_accepted(accepted_at.unwrap_or(at)) {
                        return Err(differs(&step));
                    }
                }
                _ => return Err(ReplayError::UnknownStep { seq, step }),
            },
        }
        if d.document.revision != seq {
            return Err(differs("version"));
        }
    }
    Ok(d)
}

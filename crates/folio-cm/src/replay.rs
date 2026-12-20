//! Plays a stored op log (`draft_ops`, oldest first) through folio-core: the check that
//! CM's history gives the same Draft on the new model.

use crate::wire::{AnalystOp, DraftOp, Reopen};
use crate::{CmDraft, CmError, KeptPlan};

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

/// One logged op: the op and its time, in log order.
pub fn replay<P: KeptPlan + Clone>(
    request: u64,
    log: impl IntoIterator<Item = (DraftOp<P>, i64)>,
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
            DraftOp::Person(p) => d.apply_person(&p).map_err(refused)?,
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
                "undo" | "back" => {
                    let how = d.reopen(at, false, false).map_err(refused)?;
                    let want = if step == "undo" { Reopen::Undo } else { Reopen::Back };
                    if how != want {
                        return Err(differs(&step));
                    }
                }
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

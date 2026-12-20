//! CM's Spec, built from folio's outcome (cm-model's draft_spec.rs).

use std::fmt::Write as _;

use folio_core::{Outcome, Section};

use crate::CmDraft;
use crate::convert::{author_back, tldr_back};
use crate::wire::{Spec, SpecDecision};

fn heading(s: Option<Section>) -> &'static str {
    match s {
        Some(Section::Goal) => "Goal",
        Some(Section::What) | None => "What we do",
        Some(Section::Bounds) => "Bounds",
        Some(Section::Check) => "How to check",
        Some(Section::FindingOut) => "Finding out",
    }
}

impl<P> CmDraft<P> {
    /// The Spec this Draft reads as now.
    pub fn spec(&self) -> Spec {
        let out = Outcome::of(&self.document);
        let mut md = String::new();
        let _ = writeln!(md, "**TL;DR.** {}", out.tldr.decided);
        if let Some(r) = &out.tldr.risk {
            let _ = writeln!(md, "**Risk.** {r}");
        }
        let mut section = None;
        for b in &out.blocks {
            if section != Some(b.section) {
                section = Some(b.section);
                if !md.ends_with("\n\n") {
                    md.push('\n');
                }
                let _ = write!(md, "## {}\n\n", heading(b.section));
            }
            let _ = writeln!(md, "{}\n", b.text.trim_end());
        }
        Spec {
            request: self.request,
            draft_version: out.revision,
            tldr: tldr_back(&out.tldr),
            decisions: out
                .decisions
                .iter()
                .map(|d| SpecDecision {
                    block: d.block.clone(),
                    question: d.question.clone(),
                    answer: d.answer.clone(),
                    decided_by: author_back(d.decided_by),
                    product: d.product,
                })
                .collect(),
            markdown: md.trim_end().to_string() + "\n",
        }
    }
}

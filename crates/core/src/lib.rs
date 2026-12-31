//! The layer model of Ashling's editor: a document built from layers of areas, their states,
//! projection, editing, reverts, forks and the operation log that keeps it.

pub use crate::{
	atoms::AtomId,
	classified::{Classified, Clipping},
	dictation::{Aside, AsideKind, sentences, spoken},
	document::{Branch, BranchId, Document, ForkOrigin, Refusal, State},
	edit::Side,
	format::{Dressed, NamedStyle, Styled, StyledBy},
	layer::{Kind, LayerId, RevertRecord},
	op::{IDLE, Op},
	prose::{LINE, PARAGRAPH, SCENE_BREAK, from_plain, to_plain},
	saved::Unreadable,
	view::{AreaView, Boundary, Hidden, LayerView, Mark, Setting, Span, View, Written},
};

mod atoms;
mod classified;
mod dictation;
mod document;
mod edit;
mod fork;
mod format;
mod layer;
mod op;
mod prose;
mod rework;
mod saved;
mod view;

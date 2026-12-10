//! The hint ladder. Each request for a hint at one spot moves one rung
//! up: a question back, where it is taught, a narrower hint, the name of
//! the function or the idea. The rung is chosen here, in code; the model
//! is only told which rung to speak from. No rung is the code.

use learn_types::tutor::Rung;

/// The rung the next hint is on, after `last` (none yet: the first), and
/// whether a request after it would climb further. Hints stop at `top`.
pub fn climb(last: Option<Rung>, top: Rung) -> (Rung, bool) {
    let next = match last {
        None => Rung::Question,
        Some(rung) => Rung::from_number(rung.number() + 1).unwrap_or(Rung::Name),
    }
    .min(top);
    (next, next < top)
}

/// Whether the hint on `rung` may be told the right answer of a lesson's
/// question. The first two rungs are not: what the model does not know
/// it cannot let slip.
pub fn knows_answer(rung: Rung) -> bool {
    rung >= Rung::Narrower
}

/// What the model is told to do on `rung`.
pub fn instruction(rung: Rung) -> &'static str {
    match rung {
        Rung::Question => {
            "Hint rung 1 of 4, a question back. Ask the learner ONE short question that makes them say what they have tried or what they expect, so that you both find where their thinking stops. Give no information about the answer, name no function, and write no code."
        }
        Rung::Pointer => {
            "Hint rung 2 of 4, a pointer. Say which lesson step (from the lesson steps given below) teaches what is needed here, and what to look for when reading it again. Do not restate what the step says, name no function, and write no code."
        }
        Rung::Narrower => {
            "Hint rung 3 of 4, a narrower hint. Say what to look at or what to compare: the one place, quantity or case where the learner's attention should go. Do not give the answer, do not name the function, and write no code."
        }
        Rung::Name => {
            "Hint rung 4 of 4, the last: the name. Name the function, the instruction or the idea that is needed, in one or two sentences, and nothing about how to write it. Write no code: a name in backticks is the most you may give."
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_request_moves_one_rung() {
        let mut last = None;
        let mut seen = Vec::new();
        for _ in 0..6 {
            let (rung, more) = climb(last, Rung::Name);
            seen.push((rung.number(), more));
            last = Some(rung);
        }
        assert_eq!(
            seen,
            [
                (1, true),
                (2, true),
                (3, true),
                (4, false),
                (4, false),
                (4, false)
            ]
        );
    }

    #[test]
    fn the_ladder_stops_where_the_owner_set_it() {
        assert_eq!(climb(None, Rung::Question), (Rung::Question, false));
        assert_eq!(
            climb(Some(Rung::Question), Rung::Pointer),
            (Rung::Pointer, false)
        );
        assert_eq!(
            climb(Some(Rung::Pointer), Rung::Pointer),
            (Rung::Pointer, false)
        );
        // Lowering the top after a climb brings the next hint down to it.
        assert_eq!(
            climb(Some(Rung::Name), Rung::Pointer),
            (Rung::Pointer, false)
        );
        assert_eq!(
            climb(Some(Rung::Pointer), Rung::Name),
            (Rung::Narrower, true)
        );
    }

    #[test]
    fn no_rung_asks_for_code() {
        for rung in Rung::ALL {
            let told = instruction(rung);
            assert!(told.contains("no code"), "{rung:?}");
            assert!(told.contains(&format!("rung {} of 4", rung.number())));
        }
        assert!(!knows_answer(Rung::Question) && !knows_answer(Rung::Pointer));
        assert!(knows_answer(Rung::Narrower) && knows_answer(Rung::Name));
    }
}

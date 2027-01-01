//! Independent finite model for scalar affine implications. Every nonconstant
//! premise or goal has its only real root in [-4,4]. Thus both integer tails
//! are constant in sign, and the larger interval here also witnesses them.
use velvet_compiler::Proof;

const GOALS: [[i64; 2]; 5] = [[-1, 0], [0, 1], [0, -1], [1, 1], [1, -1]];

fn scalar([offset, slope]: [i64; 2], x: i64) -> Option<i64> {
    slope.checked_mul(x)?.checked_add(offset)
}

fn sound(left: [i64; 2], right: [i64; 2], goal: [i64; 2]) -> Option<bool> {
    let mut inhabited = false;
    for x in -16..=16 {
        if scalar(left, x)? >= 0 && scalar(right, x)? >= 0 {
            inhabited = true;
            if scalar(goal, x)? < 0 {
                return Some(false);
            }
        }
    }
    Some(inhabited)
}

fn accepts(a: [i64; 2], b: [i64; 2], goal: [i64; 2]) -> bool {
    let Ok(mut proof) = Proof::new(1_000_000) else {
        return false;
    };
    proof.goal("scalar", &[&a, &b], &goal).is_ok()
}

#[test]
fn scalar_affine_implications() {
    let rows: Vec<_> = (-4..=4)
        .flat_map(|a| (-4..=4).map(move |b| [a, b]))
        .collect();
    let pairs = rows.iter().flat_map(|a| rows.iter().map(move |b| (*a, *b)));
    let mut tried = 0_u32;
    let mut accepted = 0_u32;
    for (left, right) in pairs {
        for goal in GOALS {
            tried = tried.saturating_add(1);
            if accepts(left, right, goal) {
                assert_eq!(
                    sound(left, right, goal),
                    Some(true),
                    "{left:?} {right:?} |- {goal:?}"
                );
                accepted = accepted.saturating_add(1);
            }
        }
    }
    assert_eq!(tried, 32_805);
    // Keep the test meaningful even if a regression starts refusing valid cases.
    assert!(accepted >= 8_152);
}

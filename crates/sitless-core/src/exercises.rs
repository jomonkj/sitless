//! The 8 built-in exercises. Text only, based on NHS back-pain guidance
//! (see the README for the source). Breaks use them in turn.

use crate::BreakKind;

/// A gentle movement shown on the pause screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Exercise {
    pub name: &'static str,
    /// One short sentence on why this helps.
    pub why: &'static str,
    pub steps: [&'static str; 3],
}

/// Shown on every break with an exercise.
pub const SAFETY_LINE: &str =
    "Move gently. Stop if you feel sharp pain, numbness or pain down your leg.";

pub const BUILTIN_EXERCISES: [Exercise; 8] = [
    Exercise {
        name: "Stand and walk",
        why: "Walking takes the load off your lower back and gets blood moving again.",
        steps: [
            "Stand up slowly.",
            "Walk at an easy pace, around the room or to get water.",
            "Let your arms swing and breathe normally.",
        ],
    },
    Exercise {
        name: "Standing back extension",
        why: "A gentle backward bend reverses the forward curve of sitting.",
        steps: [
            "Stand tall with your feet hip-width apart.",
            "Put your hands on your lower back.",
            "Lean back a little and hold for 2 seconds. Repeat 5 times.",
        ],
    },
    Exercise {
        name: "Hip flexor stretch",
        why: "Sitting keeps the front of your hips short. This stretch opens them.",
        steps: [
            "Take one big step forward, with a chair near you for balance.",
            "Bend your front knee and keep your back leg straight.",
            "Hold for 20 seconds. Change legs.",
        ],
    },
    Exercise {
        name: "Shoulder rolls",
        why: "Your shoulders and upper back get stiff at a desk.",
        steps: [
            "Stand tall and let your arms hang.",
            "Roll your shoulders up, back and down, 10 times.",
            "Then roll them forward 5 times.",
        ],
    },
    Exercise {
        name: "Calf raises",
        why: "Your calf muscles pump blood back up from your legs.",
        steps: [
            "Stand behind your chair and hold the back.",
            "Rise up on your toes, then lower slowly.",
            "Do 15 slow repeats.",
        ],
    },
    Exercise {
        name: "Standing side bend",
        why: "A slow side bend loosens the muscles along your spine.",
        steps: [
            "Stand with your feet hip-width apart.",
            "Reach one arm over your head and bend gently to the side.",
            "Hold for 10 seconds. Change sides. Do 3 on each side.",
        ],
    },
    Exercise {
        name: "March on the spot",
        why: "Lifting your knees moves your hips and wakes up your legs.",
        steps: [
            "Stand tall near your desk.",
            "Lift each knee in turn to a comfortable height.",
            "Keep a steady pace until the timer ends.",
        ],
    },
    Exercise {
        name: "Chest opener",
        why: "Opening the chest helps you stop slumping forward.",
        steps: [
            "Stand and hold your hands together behind your back.",
            "Gently draw your shoulders back and lift your chest.",
            "Hold for 15 seconds. Repeat 3 times.",
        ],
    },
];

/// Shown on a long break instead of an exercise.
pub const WALKING_BREAK: Exercise = Exercise {
    name: "Walking break",
    why: "A longer walk gives your back a real reset after a run of short breaks.",
    steps: [
        "Stand up and leave your desk.",
        "Walk at an easy pace, inside or outside.",
        "Come back when the timer ends.",
    ],
};

/// What a break of `kind` shows: the walking break for a long one,
/// `BUILTIN_EXERCISES[index]` for a short one (the first if out of range).
pub fn exercise_for(kind: BreakKind, index: usize) -> &'static Exercise {
    match kind {
        BreakKind::Long => &WALKING_BREAK,
        BreakKind::Short => BUILTIN_EXERCISES
            .get(index)
            .unwrap_or(&BUILTIN_EXERCISES[0]),
    }
}

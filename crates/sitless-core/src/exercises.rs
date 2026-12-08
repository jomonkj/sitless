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

/// Which exercises breaks use, in list order. At least one is on, and the
/// list holds at most [`Rotation::MAX`] exercises.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rotation {
    len: u8,
    /// Bit `i` set: exercise `i` is on.
    on: u64,
}

impl Rotation {
    /// Most exercises a rotation can hold.
    pub const MAX: usize = 64;

    /// `on[i]` says whether exercise `i` is on. `None` if none is on or
    /// the list is longer than [`Rotation::MAX`].
    pub fn new(on: &[bool]) -> Option<Self> {
        if on.len() > Self::MAX || !on.contains(&true) {
            return None;
        }
        let bits = on
            .iter()
            .enumerate()
            .filter(|(_, on)| **on)
            .fold(0u64, |bits, (i, _)| bits | 1 << i);
        Some(Self {
            len: on.len() as u8,
            on: bits,
        })
    }

    /// Number of exercises in the list, on or off.
    pub fn len(&self) -> usize {
        usize::from(self.len)
    }

    /// Never true: a rotation has at least one exercise on.
    pub fn is_empty(&self) -> bool {
        false
    }

    pub fn is_on(&self, index: usize) -> bool {
        index < self.len() && self.on & (1 << index) != 0
    }

    /// `index` if that exercise is on, else the next one on, wrapping.
    pub fn first_from(&self, index: usize) -> usize {
        let len = self.len();
        (0..len)
            .map(|k| (index + k) % len)
            .find(|&i| self.is_on(i))
            .expect("a rotation has an exercise on")
    }

    /// The exercise on after `index`, wrapping.
    pub fn next_after(&self, index: usize) -> usize {
        self.first_from((index + 1) % self.len())
    }
}

impl Default for Rotation {
    /// All the built-in exercises, on.
    fn default() -> Self {
        Self::new(&[true; BUILTIN_EXERCISES.len()]).expect("built-ins are on")
    }
}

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

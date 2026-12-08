//! The **Exercises** settings: the list in `config.toml`, its limits, and
//! the rotation it gives the engine.

use sitless_core::settings::{ExerciseSetting, Settings, encode, parse};
use sitless_core::{BUILTIN_EXERCISES, Rotation};

fn physio() -> ExerciseSetting {
    ExerciseSetting {
        name: "Pelvic tilt".into(),
        why: "My physio's exercise for the lower back.".into(),
        steps: vec![
            "Stand with your back to a wall.".into(),
            "Flatten your lower back against it.".into(),
            "Hold for 5 seconds.".into(),
            "Relax.".into(),
            "Repeat 10 times.".into(),
        ],
        on: true,
    }
}

#[test]
fn by_default_the_eight_built_in_exercises_are_all_on() {
    let list = &Settings::default().exercises.list;
    assert_eq!(list.len(), 8);
    for (setting, builtin) in list.iter().zip(BUILTIN_EXERCISES.iter()) {
        assert_eq!(setting.name, builtin.name);
        assert_eq!(setting.why, builtin.why);
        assert_eq!(setting.steps, builtin.steps);
        assert!(setting.on);
    }
    assert_eq!(parse("").unwrap().exercises, Settings::default().exercises);
}

#[test]
fn an_added_and_a_turned_off_exercise_survive_a_save_and_load() {
    let mut s = Settings::default();
    s.exercises.list[0].on = false;
    s.exercises.list[1].name = "Back bend".into();
    s.exercises.list.push(physio());
    let text = encode(&s);
    assert!(
        text.contains("[[exercises.list]]\nname = \"Pelvic tilt\"\n"),
        "{text}"
    );
    assert!(text.contains("on = false\n"), "{text}");
    assert_eq!(parse(&text), Ok(s));
}

#[test]
fn a_hand_written_exercise_is_on_unless_it_says_otherwise() {
    let src = "[[exercises.list]]\nname = \"  Neck turn \"\nsteps = [\" Turn your head. \"]\n";
    let s = parse(src).unwrap();
    assert_eq!(
        s.exercises.list,
        vec![ExerciseSetting {
            name: "Neck turn".into(),
            why: String::new(),
            steps: vec!["Turn your head.".into()],
            on: true,
        }]
    );
}

#[test]
fn every_exercise_off_is_refused_with_its_line() {
    let src = "[breaks]\nsitting_time = 30\n\n[[exercises.list]]\nname = \"A\"\nsteps = [\"a\"]\non = false\n";
    let e = parse(src).unwrap_err();
    assert_eq!(e.message, "keep at least 1 exercise on");
    assert_eq!(e.line, Some(4));
}

#[test]
fn six_steps_are_refused_with_the_line_of_the_exercise() {
    let src =
        "[[exercises.list]]\nname = \"Long\"\nsteps = [\"1\", \"2\", \"3\", \"4\", \"5\", \"6\"]\n";
    let e = parse(src).unwrap_err();
    assert_eq!(e.message, "Long needs 1 to 5 steps, not 6");
    assert_eq!(e.line, Some(3));
}

#[test]
fn exercise_text_limits() {
    let one = |name: &str, why: &str, steps: &str| {
        let src =
            format!("[[exercises.list]]\nname = {name:?}\nwhy = {why:?}\nsteps = [{steps}]\n");
        parse(&src).map(|_| ()).map_err(|e| (e.line, e.message))
    };
    assert_eq!(one("Ok", "", "\"a\""), Ok(()));
    assert_eq!(
        one(" ", "", "\"a\""),
        Err((Some(2), "an exercise has no name".into()))
    );
    assert_eq!(
        one(&"x".repeat(61), "", "\"a\""),
        Err((
            Some(2),
            "an exercise name is longer than 60 characters".into()
        ))
    );
    assert_eq!(
        one("Ok", &"y".repeat(201), "\"a\""),
        Err((
            Some(3),
            "the reason for Ok is longer than 200 characters".into()
        ))
    );
    assert_eq!(
        one("Ok", "", "\"a\", \" \""),
        Err((Some(4), "a step of Ok is empty".into()))
    );
    assert_eq!(
        one("Ok", "", &format!("{:?}", "z".repeat(201))),
        Err((Some(4), "a step of Ok is longer than 200 characters".into()))
    );
    assert_eq!(
        one("Ok", "", ""),
        Err((Some(4), "Ok needs 1 to 5 steps, not 0".into()))
    );
}

#[test]
fn two_exercises_with_one_name_are_refused() {
    let src = "[[exercises.list]]\nname = \"Walk\"\nsteps = [\"a\"]\n\n[[exercises.list]]\nname = \"walk\"\nsteps = [\"b\"]\n";
    let e = parse(src).unwrap_err();
    assert_eq!(e.message, "walk is in exercises twice");
    assert_eq!(e.line, Some(6));
}

#[test]
fn an_unknown_exercise_key_is_refused() {
    let e = parse("[[exercises.list]]\nname = \"A\"\nsteps = [\"a\"]\nrepeat = 3\n").unwrap_err();
    assert!(e.message.contains("repeat"), "{}", e.message);
    assert!(e.line.is_some());
}

#[test]
fn at_most_fifty_exercises() {
    let mut s = Settings::default();
    while s.exercises.list.len() < 50 {
        let mut ex = physio();
        ex.name = format!("Mine {}", s.exercises.list.len());
        s.exercises.list.push(ex);
    }
    assert_eq!(s.validate(), Ok(()));
    assert_eq!(parse(&encode(&s)), Ok(s.clone()));
    s.exercises.list.push(physio());
    let e = s.validate().unwrap_err();
    assert_eq!(e.line, None);
    assert_eq!(e.message, "exercises can list at most 50, not 51");
}

#[test]
fn validate_refuses_turning_off_the_last_exercise() {
    let mut s = Settings::default();
    for ex in &mut s.exercises.list {
        ex.on = false;
    }
    assert_eq!(
        s.validate().unwrap_err().to_string(),
        "keep at least 1 exercise on"
    );
}

#[test]
fn the_schedule_uses_the_exercises_that_are_on() {
    let mut s = Settings::default();
    s.exercises.list[0].on = false;
    s.exercises.list.push(physio());
    let mut on = [true; 9];
    on[0] = false;
    assert_eq!(s.schedule().exercises, Rotation::new(&on).unwrap());
    assert_eq!(
        Settings::default().schedule().exercises,
        Rotation::default()
    );
}

#[test]
fn trimmed_removes_spaces_around_every_text() {
    let mut s = Settings::default();
    s.exercises.list.push(ExerciseSetting {
        name: " Pelvic tilt ".into(),
        why: " Why. ".into(),
        steps: vec![" One. ".into()],
        on: true,
    });
    let s = s.exercises.trimmed();
    let last = s.list.last().unwrap();
    assert_eq!(last.name, "Pelvic tilt");
    assert_eq!(last.why, "Why.");
    assert_eq!(last.steps, vec!["One.".to_string()]);
}

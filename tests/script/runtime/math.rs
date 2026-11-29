use super::{failure, pipe};

#[test]
fn add_sums_every_value() {
    assert_eq!(pipe("/add 10 20 30"), "60");
    assert_eq!(pipe("/add [1, 2, 3]"), "6");
}

#[test]
fn add_reads_a_value_that_names_a_variable() {
    assert_eq!(pipe("/let i 5 | /add 10 i 30"), "45");
}

#[test]
fn sub_takes_the_rest_away_from_the_first() {
    assert_eq!(pipe("/sub 10 2 3"), "5");
}

#[test]
fn mul_multiplies_every_value() {
    assert_eq!(pipe("/mul 2 3 4"), "24");
}

#[test]
fn div_and_mod_take_two_values_and_answer_zero_for_a_zero_divisor() {
    assert_eq!(pipe("/div 10 4"), "2.5");
    assert_eq!(pipe("/mod 10 3"), "1");
    assert_eq!(pipe("/div 10 0"), "0");
    assert_eq!(pipe("/mod 10 0"), "0");
}

#[test]
fn pow_raises_the_first_value_to_the_second() {
    assert_eq!(pipe("/pow 2 10"), "1024");
}

#[test]
fn min_and_max_pick_one_of_the_values() {
    assert_eq!(pipe("/min 3 1 2"), "1");
    assert_eq!(pipe("/max 3 1 2"), "3");
}

#[test]
fn abs_sqrt_and_round_work_on_the_first_value() {
    assert_eq!(pipe("/abs -7"), "7");
    assert_eq!(pipe("/sqrt 81"), "9");
    assert_eq!(pipe("/round 2.5"), "3");
    assert_eq!(pipe("/round 2.4"), "2");
    assert_eq!(pipe("/round -2.5"), "-2");
}

#[test]
fn sin_cos_and_log_answer_the_function_of_the_first_value() {
    assert_eq!(pipe("/sin 0"), "0");
    assert_eq!(pipe("/cos 0"), "1");
    assert_eq!(pipe("/log 1"), "0");
}

#[test]
fn a_value_that_is_no_number_is_left_out_and_an_empty_argument_is_zero() {
    assert_eq!(pipe("/add 1 nonsense 2"), "3");
    assert_eq!(pipe("/add"), "0");
    assert_eq!(pipe("/abs"), "0");
}

#[test]
fn a_whole_result_is_written_without_a_fraction() {
    assert_eq!(pipe("/div 9 3"), "3");
    assert_eq!(pipe("/add 0.1 0.2"), "0.30000000000000004");
}

#[test]
fn rand_answers_a_number_in_the_range_it_is_given() {
    for script in ["/rand", "/rand 10", "/rand from=5 to=10"] {
        let drawn: f64 = pipe(script).parse().expect("a number");
        let (low, high) = match script {
            "/rand" => (0.0, 1.0),
            "/rand 10" => (0.0, 10.0),
            _ => (5.0, 10.0),
        };
        assert!((low..=high).contains(&drawn), "{script} gave {drawn}");
    }
}

#[test]
fn rand_rounds_the_way_it_is_asked_to() {
    let floored = pipe("/rand from=5 to=6 round=floor");
    assert_eq!(floored, "5");
    let ceiled = pipe("/rand from=5.1 to=6 round=ceil");
    assert_eq!(ceiled, "6");
    let rounded: f64 = pipe("/rand from=0 to=10 round=round")
        .parse()
        .expect("a number");
    assert_eq!(rounded.fract(), 0.0);
}

#[test]
fn the_math_commands_take_the_pipe_when_they_are_given_nothing() {
    assert_eq!(pipe("/pass 16 | /sqrt"), "4");
}

#[test]
fn a_command_name_that_is_not_registered_fails_to_parse() {
    assert!(
        failure("/addd 1 2")
            .to_string()
            .contains("unknown command \"/addd\"")
    );
}

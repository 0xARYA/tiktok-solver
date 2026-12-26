use decompiler::deobfuscate;

const STRINGS: &str = r#"var s=["yba","nop"].map((function(w){return w.split("").map((function(c){return-1=="xyzabn".indexOf(c)?c:"abcdef"["xyzabn".indexOf(c)]})).join("")}));"#;

fn assert_deobfuscates(source: &str, expected: &str) {
    assert_eq!(deobfuscate(source).unwrap(), expected);
}

#[test]
fn strings_become_names_where_they_can() {
    let body = "o[s[0]]=s[1];(p=o)[s[0]];if(o[s[0]]in q)f(s[1])";
    let expected = r#"o.bed="fop";(p=o).bed;if(o.bed in q)f("fop")"#;
    assert_deobfuscates(&format!("{STRINGS}{body}"), &format!("{STRINGS}{expected}"));
}

#[test]
fn every_string_array_is_read_out() {
    let second = STRINGS.replacen("var s=", "var t=", 1);
    let arrays = format!("{STRINGS}{second}");

    assert_deobfuscates(
        &format!("{arrays}o[s[0]]=t[1]"),
        &format!(r#"{arrays}o.bed="fop""#),
    );
}

#[test]
fn strings_stay_when_the_array_is_used_as_a_whole() {
    let source = format!("{STRINGS}f(s);o[s[0]]");
    assert_deobfuscates(&source, &source);
}

#[test]
fn constant_arrays_are_inlined_and_removed() {
    assert_deobfuscates(
        "function f(a){var w;return w=[16,-8],a[w[0]]<<w[1]}",
        "function f(a){return a[16]<<(-8)}",
    );
    assert_deobfuscates(
        "function f(){var a,w;a=!(w=[4,1])[1];return a+w[0]}",
        "function f(){var a;a=!1;return a+4}",
    );
}

#[test]
fn constant_arrays_go_with_the_parentheses_around_them() {
    assert_deobfuscates(
        "function f(a){var w,v;(((w=[1]),(v=[2]),a=w[0]),(a+=v[0])),g(a)}",
        "function f(a){((a=1),(a+=2)),g(a)}",
    );
}

#[test]
fn a_statement_left_starting_with_a_function_stays_an_expression() {
    assert_deobfuscates(
        "function f(){var w;w=[4],function(){g(w[0])}()}",
        "function f(){!function(){g(4)}()}",
    );
}

#[test]
fn a_branch_whose_only_statement_goes_away_stays_empty() {
    assert_deobfuscates(
        "function f(a){var w;if(a)w=[1];g(w[0])}",
        "function f(a){if(a);g(1)}",
    );
}

#[test]
fn constant_arrays_stay_when_written_twice_or_modified_or_read_past_the_end() {
    for source in [
        "function f(){var w;w=[1],g(w[0]),w=[2],g(w[0])}",
        "function f(){var w;w=[1],w[0]=2,g(w[0])}",
        "function f(){var w;w=[1],w[0]++,g(w[0])}",
        "function f(){var w;w=[1],g(w[3])}",
    ] {
        assert_deobfuscates(source, source);
    }
}

#[test]
fn function_tables_become_named_functions() {
    assert_deobfuscates(
        "var t=[function(a){return a},function(){return t[0](1)}];t[1]()",
        "var t_0=function(a){return a},t_1=function(){return t_0(1)};t_1()",
    );
}

#[test]
fn function_tables_stay_when_a_function_receives_the_table_or_a_name_is_taken() {
    for source in [
        "var t=[function(){return this}];t[0]()",
        "var t_0=5;var t=[function(){return 1}];t[0](t_0)",
    ] {
        assert_deobfuscates(source, source);
    }
}

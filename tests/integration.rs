use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};

static TEST_COUNTER: AtomicU64 = AtomicU64::new(0);

fn bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_gdcontext"))
}

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(name: &str) -> Self {
        let id = TEST_COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "gdcontext_test_{}_{}_{}",
            std::process::id(),
            id,
            name
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create temp dir");
        Self { path: dir }
    }

    fn write(&self, rel: &str, content: &str) -> PathBuf {
        let p = self.path.join(rel);
        if let Some(parent) = p.parent() {
            fs::create_dir_all(parent).expect("create parent dir");
        }
        fs::write(&p, content).expect("write fixture");
        p
    }

    fn run(&self, args: &[&str], stdin_bytes: Option<&[u8]>) -> Output {
        self.run_with_env(args, stdin_bytes, &[])
    }

    fn run_with_env(&self, args: &[&str], stdin_bytes: Option<&[u8]>, envs: &[(&str, &str)]) -> Output {
        let mut cmd = Command::new(bin());
        cmd.current_dir(&self.path)
            .args(args)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        for (k, v) in envs {
            cmd.env(k, v);
        }
        if stdin_bytes.is_some() {
            cmd.stdin(Stdio::piped());
        } else {
            cmd.stdin(Stdio::null());
        }
        let mut child = cmd.spawn().expect("spawn gdcontext");
        if let Some(bytes) = stdin_bytes {
            child
                .stdin
                .as_mut()
                .unwrap()
                .write_all(bytes)
                .expect("write stdin");
        }
        child.wait_with_output().expect("wait gdcontext")
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn stdout_str(out: &Output) -> String {
    String::from_utf8(out.stdout.clone()).expect("stdout utf8")
}

fn stderr_str(out: &Output) -> String {
    String::from_utf8(out.stderr.clone()).expect("stderr utf8")
}

const SAMPLE_GD: &str = "\
## Enemy controller.
@tool
class_name Enemy
extends CharacterBody2D

signal died(killer: Node)

const CONFIG: Dictionary = {
\t\"fake\": \"func not_a_func():\",
\t\"max_hp\": 100,
}

enum State {
\tIDLE,
\tATTACK,
}

## Current hit points.
@export_range(0, 100)
var health: int = 100:
\tset(v):
\t\thealth = clampi(v, 0, 100)
\tget:
\t\treturn health

@onready var sprite: Sprite2D = $Sprite2D

func _ready() -> void:
\tvar msg := \"\"\"
func also_not_a_func():
\tpass
\"\"\"
\tprint(msg)

@rpc(\"any_peer\")
func attack(
\ttarget: Node,
\tdamage: int = 10,
) -> bool:
\ttarget.receive_hit(damage)
\treturn true

static func create_default() -> Enemy:
\treturn Enemy.new()

class AttackState extends State:
\tvar cooldown: float = 1.0

\tfunc enter() -> void:
\t\tcooldown = 0.0
";

const SAMPLE_TSCN: &str = "\
[gd_scene load_steps=4 format=3 uid=\"uid://enemy\"]

[ext_resource type=\"Script\" path=\"res://enemy.gd\" id=\"1_abc\"]
[ext_resource type=\"PackedScene\" path=\"res://weapon.tscn\" id=\"2_xyz\"]

[sub_resource type=\"RectangleShape2D\" id=\"Rect_1\"]
size = Vector2(32, 64)

[node name=\"Enemy\" type=\"CharacterBody2D\"]
script = ExtResource(\"1_abc\")
note = \"multi-line
[node name=\\\"FakeNode\\\" type=\\\"Node\\\"]
still inside string\"

[node name=\"Collision\" type=\"CollisionShape2D\" parent=\".\"]
shape = SubResource(\"Rect_1\")

[node name=\"Pivot\" type=\"Node2D\" parent=\".\"]

[node name=\"Weapon\" parent=\"Pivot\" instance=ExtResource(\"2_xyz\")]
position = Vector2(8, 0)

[node name=\"Mesh\" parent=\"Pivot/Weapon\"]
visible = true

[connection signal=\"body_entered\" from=\"Hitbox\" to=\".\" method=\"_on_hitbox_body_entered\"]

[editable path=\"Pivot/Weapon\"]
";

const SAMPLE_TRES: &str = "\
[gd_resource type=\"Resource\" script_class=\"WeaponData\" load_steps=3 format=3]

[ext_resource type=\"Script\" path=\"res://weapon_data.gd\" id=\"1_def\"]

[sub_resource type=\"Curve\" id=\"Curve_1\"]
_data = [Vector2(0, 0), 0.0, 0.0, 0, 0]

[resource]
script = ExtResource(\"1_def\")
damage = 25
";

#[test]
fn test_outline_gd_tscn_tres_text_and_empty() {
    let dir = TempDir::new("outline_all");
    dir.write("enemy.gd", SAMPLE_GD);
    dir.write("enemy.tscn", SAMPLE_TSCN);
    dir.write("sword.tres", SAMPLE_TRES);
    dir.write("notes.txt", "alpha\nbeta\ngamma\n");
    dir.write("empty.txt", "");

    let out = dir.run(
        &[
            "outline",
            "enemy.gd",
            "enemy.tscn",
            "sword.tres",
            "notes.txt",
            "empty.txt",
        ],
        None,
    );
    assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr_str(&out));

    let text = stdout_str(&out);
    let expected = "\
=== enemy.gd ===
  1-4     @tool class_name Enemy extends CharacterBody2D
  6       signal died(killer: Node)
  8-11    const CONFIG: Dictionary
  13-16   enum State
  18-24   @export_range var health: int
  26      @onready var sprite: Sprite2D
  28-33   func _ready() -> void
  35-41   @rpc func attack(target: Node, damage: int = 10) -> bool
  43-44   static func create_default() -> Enemy
  46      class AttackState extends State
  47      ├── var cooldown: float
  49-50   └── func enter() -> void

=== enemy.tscn ===
  1       [gd_scene] format=3
  6-7     [sub_resource] 1 RectangleShape2D (folded)
  9-13    Enemy (CharacterBody2D) script=res://enemy.gd
  15-16   ├── Collision (CollisionShape2D)
  18      └── Pivot (Node2D)
  20-21       └── Weapon (instance=res://weapon.tscn)
  23-24           └── Mesh (override)
  26      [connection] Hitbox.body_entered -> ._on_hitbox_body_entered
  28      [editable] Pivot/Weapon

=== sword.tres ===
  1       [gd_resource] type=\"Resource\" script_class=\"WeaponData\" format=3
  5-6     [sub_resource] 1 Curve (folded)
  8-10    [resource] script=res://weapon_data.gd

=== notes.txt ===
  1-3     text (3 lines)

=== empty.txt ===
  (empty)
";
    assert_eq!(text, expected);
}

#[test]
fn test_outline_json_is_flat_and_schema_minimal() {
    let dir = TempDir::new("outline_json");
    dir.write("enemy.gd", SAMPLE_GD);
    dir.write("enemy.tscn", SAMPLE_TSCN);

    let out = dir.run(&["outline", "--json", "enemy.gd", "enemy.tscn"], None);
    assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr_str(&out));

    let text = stdout_str(&out);
    assert!(!text.contains("\"depth\""));
    assert!(!text.contains("\"parent\""));
    assert!(!text.contains("\"file_version\""));

    let lines: Vec<&str> = text.lines().collect();
    // 12 blocks in enemy.gd (including AttackState members) + 11 sections in enemy.tscn
    assert_eq!(lines.len(), 23);
    assert_eq!(
        lines[0],
        r#"{"range":{"file":"enemy.gd","start_line":1,"end_line":4},"kind":"class_decl","name":"Enemy","signature":"@tool class_name Enemy extends CharacterBody2D"}"#
    );
    assert_eq!(
        lines[9],
        r#"{"range":{"file":"enemy.gd","start_line":46,"end_line":46},"kind":"inner_class","name":"AttackState","signature":"class AttackState extends State"}"#
    );
    assert_eq!(
        lines[10],
        r#"{"range":{"file":"enemy.gd","start_line":47,"end_line":47},"kind":"var","name":"cooldown","scope":["AttackState"],"signature":"var cooldown: float"}"#
    );
    assert_eq!(
        lines[11],
        r#"{"range":{"file":"enemy.gd","start_line":49,"end_line":50},"kind":"function","name":"enter","scope":["AttackState"],"signature":"func enter() -> void"}"#
    );
    assert_eq!(
        lines[19],
        r#"{"range":{"file":"enemy.tscn","start_line":20,"end_line":21},"kind":"node","name":"Weapon","scope":["Enemy","Pivot"],"signature":"Weapon (instance=res://weapon.tscn)"}"#
    );
    assert_eq!(
        lines[20],
        r#"{"range":{"file":"enemy.tscn","start_line":23,"end_line":24},"kind":"node","name":"Mesh","scope":["Enemy","Pivot","Weapon"],"signature":"Mesh (override)"}"#
    );
}

#[test]
fn test_locate_gd_tscn_sparse_tree_and_json() {
    let dir = TempDir::new("locate_tree");
    dir.write("enemy.gd", SAMPLE_GD);
    dir.write("enemy.tscn", SAMPLE_TSCN);
    dir.write("notes.txt", "one\ntwo\nthree\n");

    // Hit leaf node Weapon (line 21) ONLY -> Enemy & Pivot must appear as name-only ancestors!
    // Also hit two lines in attack() (lines 38, 40), a line inside AttackState (line 49), and notes.txt:2:5
    let out = dir.run(
        &[
            "locate",
            "enemy.gd:40",
            "enemy.gd:38:4",
            "enemy.gd:49",
            "enemy.tscn:21",
            "notes.txt:2:5",
        ],
        None,
    );
    assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr_str(&out));

    let expected_text = "\
=== enemy.gd ===
  35-41   @rpc func attack(target: Node, damage: int = 10) -> bool  [matches: 38, 40]
          38: damage: int = 10,
          40: target.receive_hit(damage)
          class AttackState extends State
  49-50   └── func enter() -> void  [matches: 49]
              49: func enter() -> void:

=== enemy.tscn ===
          Enemy
          └── Pivot
  20-21       └── Weapon (instance=res://weapon.tscn)  [matches: 21]
                  21: position = Vector2(8, 0)

=== notes.txt ===
  2       text  [matches: 2]
          2: two
";
    assert_eq!(stdout_str(&out), expected_text);

    // JSON mode for inner class method hit must NOT include unhit inner_class ancestor
    let out_gd_json = dir.run(&["locate", "--json", "enemy.gd:49"], None);
    assert_eq!(out_gd_json.status.code(), Some(0));
    assert_eq!(
        stdout_str(&out_gd_json).trim(),
        r#"{"block":{"range":{"file":"enemy.gd","start_line":49,"end_line":50},"kind":"function","name":"enter","scope":["AttackState"],"signature":"func enter() -> void"},"matches":[{"start_line":49,"end_line":49}]}"#
    );

    // Now test hitting BOTH ancestor (Enemy line 10) AND descendant (Mesh line 24) AND connection (line 26)
    let out_both = dir.run(
        &["locate", "enemy.tscn:10", "enemy.tscn:24", "enemy.tscn:26"],
        None,
    );
    assert_eq!(out_both.status.code(), Some(0));
    let expected_both = "\
=== enemy.tscn ===
  9-13    Enemy (CharacterBody2D) script=res://enemy.gd  [matches: 10]
          10: script = ExtResource(\"1_abc\")
          └── Pivot
              └── Weapon
  23-24           └── Mesh (override)  [matches: 24]
                      24: visible = true
  26      [connection] Hitbox.body_entered -> ._on_hitbox_body_entered  [matches: 26]
          26: [connection signal=\"body_entered\" from=\"Hitbox\" to=\".\" method=\"_on_hitbox_body_entered\"]
";
    assert_eq!(stdout_str(&out_both), expected_both);

    // JSON mode must NOT include unhit ancestors (Enemy/Pivot) when only Weapon matched
    let out_json = dir.run(&["locate", "--json", "enemy.tscn:21"], None);
    assert_eq!(out_json.status.code(), Some(0));
    assert_eq!(
        stdout_str(&out_json).trim(),
        r#"{"block":{"range":{"file":"enemy.tscn","start_line":20,"end_line":21},"kind":"node","name":"Weapon","scope":["Enemy","Pivot"],"signature":"Weapon (instance=res://weapon.tscn)"},"matches":[{"start_line":21,"end_line":21}]}"#
    );
}

#[test]
fn test_locate_cross_block_and_uncovered_lines() {
    let dir = TempDir::new("locate_cross");
    dir.write("enemy.gd", SAMPLE_GD);

    // 1. Mixed range (lines 5-7: line 5 blank, line 6 signal, line 7 blank) -> blank gaps ignored
    let out = dir.run(&["locate", "enemy.gd:5-7"], None);
    assert_eq!(out.status.code(), Some(0));
    let expected = "\
=== enemy.gd ===
  6       signal died(killer: Node)  [matches: 6]
          6: signal died(killer: Node)
";
    assert_eq!(stdout_str(&out), expected);

    // 2. Blank-only single-line range -> single-line `blank` block (no preview line)
    let out_blank = dir.run(&["locate", "enemy.gd:5"], None);
    assert_eq!(out_blank.status.code(), Some(0));
    let expected_blank = "\
=== enemy.gd ===
  5       blank  [matches: 5]
";
    assert_eq!(stdout_str(&out_blank), expected_blank);

    let out_blank_json = dir.run(&["locate", "--json", "enemy.gd:5"], None);
    assert_eq!(out_blank_json.status.code(), Some(0));
    assert_eq!(
        stdout_str(&out_blank_json).trim(),
        r#"{"block":{"range":{"file":"enemy.gd","start_line":5,"end_line":5},"kind":"blank","signature":"blank"},"matches":[{"start_line":5,"end_line":5}]}"#
    );

    // 3. Multi-line blank-only range + non-blank comment gap + blank line inside function preview
    dir.write(
        "gaps.gd",
        "\n   \n\n# standalone note\n\nfunc run() -> void:\n\tvar a = 1\n\n\tvar b = 2\n",
    );

    let out_multi_blank = dir.run(&["locate", "gaps.gd:1-3"], None);
    assert_eq!(out_multi_blank.status.code(), Some(0));
    assert_eq!(
        stdout_str(&out_multi_blank),
        "=== gaps.gd ===\n  1-3     blank  [matches: 1-3]\n"
    );

    // Range 1-9 covers blank lines (1-3, 5), comment (4), and func run (6-9 with blank line 8):
    // blank gaps are dropped, comment stays as `text`, and blank line 8 is omitted from preview.
    let out_mixed = dir.run(&["locate", "gaps.gd:1-9"], None);
    assert_eq!(out_mixed.status.code(), Some(0));
    let expected_mixed = "\
=== gaps.gd ===
  4       text  [matches: 4]
          4: # standalone note
  6-9     func run() -> void  [matches: 6-9]
          6: func run() -> void:
          7: var a = 1
          9: var b = 2
";
    assert_eq!(stdout_str(&out_mixed), expected_mixed);
}

#[test]
fn test_read_span_raw_output_and_block_bytes_folding() {
    let dir = TempDir::new("read_folded");
    dir.write("enemy.gd", SAMPLE_GD);
    dir.write("enemy.tscn", SAMPLE_TSCN);

    // enemy.tscn:9-13 is 5 lines (152 bytes -> folded at 120),
    // enemy.gd:35-41 is 7 lines (116 bytes -> kept), enemy.gd:6 is 1 line (26 bytes -> kept)
    let out = dir.run(
        &[
            "read",
            "--block-bytes",
            "120",
            "enemy.tscn:9-13",
            "enemy.gd:35-41",
            "enemy.gd:6",
        ],
        None,
    );
    // Folding is NOT an error -> exit code 0!
    assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr_str(&out));

    let expected = "\
=== enemy.tscn:9-13 (5 lines, 152 bytes, folded) ===
[node name=\"Enemy\" type=\"CharacterBody2D\"] ...

=== enemy.gd:35-41 (7 lines) ===
@rpc(\"any_peer\")
func attack(
\ttarget: Node,
\tdamage: int = 10,
) -> bool:
\ttarget.receive_hit(damage)
\treturn true

=== enemy.gd:6 (1 line) ===
signal died(killer: Node)
";
    assert_eq!(stdout_str(&out), expected);
}

#[test]
fn test_rejects_removed_and_unknown_flags() {
    let dir = TempDir::new("read_reject");
    dir.write("a.txt", "hello\n");

    for args in [
        &["read", "--json", "a.txt"][..],
        &["read", "--max-lines", "10", "a.txt"][..],
        &["read", "--max-block-lines", "10", "a.txt"][..],
        &["read", "--max-bytes", "10", "a.txt"][..],
        &["read", "--max-total", "10", "a.txt"][..],
        &["read", "--max-block-bytes", "10", "a.txt"][..],
        &["read", "--max-total-bytes", "10", "a.txt"][..],
        &["read", "--stdin", "a.txt"][..],
        &["outline", "--stdin", "-0"][..],
        &["outline", "--color", "always", "a.txt"][..],
        &["locate", "--input", "rg"][..],
        &["locate", "-p", "a.txt"][..],
        &["locate", "--preview", "a.txt"][..],
    ] {
        let out = dir.run(args, None);
        assert_eq!(out.status.code(), Some(2), "expected exit 2 for {args:?}");
    }
}

#[test]
fn test_full_pipeline_rg_json_to_locate_to_read() {
    if !Path::new("/usr/bin/rg").exists() {
        return;
    }

    let dir = TempDir::new("pipeline_rg");
    dir.write("enemy.gd", SAMPLE_GD);
    dir.write("enemy.tscn", SAMPLE_TSCN);

    // Step 1: real ripgrep --json search for `receive_hit` and multi-line match
    let rg_out = Command::new("rg")
        .current_dir(&dir.path)
        .args(["--json", "receive_hit"])
        .output()
        .expect("run rg");
    assert!(rg_out.status.success());

    // Step 2: pipe directly into `gdcontext locate --json` (auto-detects stdin + rg --json)
    let locate_out = dir.run(&["locate", "--json"], Some(&rg_out.stdout));
    assert_eq!(
        locate_out.status.code(),
        Some(0),
        "stderr: {}",
        stderr_str(&locate_out)
    );
    assert!(stdout_str(&locate_out).contains("\"name\":\"attack\""));

    // Step 3: pipe directly into `gdcontext read --block-bytes 4096`
    let read_out = dir.run(&["read", "--block-bytes", "4096"], Some(&locate_out.stdout));
    assert_eq!(
        read_out.status.code(),
        Some(0),
        "stderr: {}",
        stderr_str(&read_out)
    );
    let read_text = stdout_str(&read_out);
    assert!(read_text.starts_with("=== enemy.gd:35-41 (7 lines) ===\n@rpc(\"any_peer\")\n"));
    assert!(read_text.contains("\ttarget.receive_hit(damage)\n"));
    // Ensure NO line numbers were added to content lines
    assert!(!read_text.contains("35|"));

    // Multi-line rg -U test
    let rg_ml = Command::new("rg")
        .current_dir(&dir.path)
        .args(["--json", "-U", "target: Node,\n\tdamage: int"])
        .output()
        .expect("run rg -U");
    assert!(rg_ml.status.success());
    let locate_ml = dir.run(&["locate"], Some(&rg_ml.stdout));
    assert_eq!(locate_ml.status.code(), Some(0));
    assert!(stdout_str(&locate_ml).contains("[matches: 37-38]"));
}

#[test]
fn test_stdin_nul_delimited_and_partial_error_tolerance() {
    let dir = TempDir::new("nul_and_errors");
    dir.write("enemy.gd", SAMPLE_GD);

    // Pass one missing file and one valid file via NUL-delimited stdin (auto-detected)
    let stdin_data = b"missing.gd\0enemy.gd\0";
    let out = dir.run(&["outline"], Some(stdin_data));
    assert_eq!(out.status.code(), Some(1));
    assert!(stderr_str(&out).contains("gdcontext: missing.gd:"));
    assert!(stdout_str(&out).contains("=== enemy.gd ===\n  1-4"));

    // Non-UTF-8 path in ripgrep JSON stream must error explicitly, not silently mangle
    let bad_rg = br#"{"type":"match","data":{"path":{"bytes":"//8="},"lines":{"text":"hi\n"},"line_number":1,"submatches":[{"start":0,"end":2}]}}"#;
    let out_bad = dir.run(&["locate"], Some(bad_rg));
    assert_eq!(out_bad.status.code(), Some(1));
    assert!(stderr_str(&out_bad).contains("non-UTF-8 path"));

    // Out-of-bounds range in read
    let out_oob = dir.run(&["read", "enemy.gd:1-999", "enemy.gd:6"], None);
    assert_eq!(out_oob.status.code(), Some(1));
    assert!(stderr_str(&out_oob).contains("out of bounds"));
    assert!(stdout_str(&out_oob).contains("=== enemy.gd:6 (1 line) ==="));
}

#[test]
fn test_gdscript_edge_cases_and_no_trailing_newline_read() {
    let dir = TempDir::new("gd_edges");
    let gd = "\
extends Node

@export_group(\"Combat\")
@export var power: int = 5
static var count := 0
enum { A, B }
func noop(): pass";
    dir.write("edge.gd", gd);

    let out = dir.run(&["outline", "edge.gd"], None);
    assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr_str(&out));
    let expected = "\
=== edge.gd ===
  1       extends Node
  3-4     @export var power: int
  5       static var count
  6       enum
  7       func noop()
";
    assert_eq!(stdout_str(&out), expected);

    // Full-file read without trailing newline must emit valid newline-terminated span
    let read_out = dir.run(&["read", "edge.gd"], None);
    assert_eq!(read_out.status.code(), Some(0));
    let expected_read = format!("=== edge.gd:1-7 (7 lines) ===\n{gd}\n");
    assert_eq!(stdout_str(&read_out), expected_read);
}

#[test]
fn test_parallel_deterministic_order_and_fd_pipeline() {
    let dir = TempDir::new("parallel_fd");
    let mut files = Vec::new();
    for i in 0..12 {
        let name = format!("f{i:02}.gd");
        dir.write(
            &name,
            &format!("extends Node\n\nfunc run_{i}() -> void:\n\tpass\n"),
        );
        files.push(name);
    }

    let mut args = vec!["outline"];
    let refs: Vec<&str> = files.iter().map(String::as_str).collect();
    args.extend(refs);

    let out = dir.run(&args, None);
    assert_eq!(out.status.code(), Some(0));
    let text = stdout_str(&out);
    // Verify strict deterministic order f00 .. f11
    let mut last_pos = 0;
    for i in 0..12 {
        let needle = format!("=== f{i:02}.gd ===\n");
        let pos = text.find(&needle).expect("file present");
        assert!(pos >= last_pos, "order violated at f{i:02}.gd");
        last_pos = pos;
    }

    // Real fd -e gd -0 | gdcontext outline --json (auto-detects NUL-delimited stdin)
    if Path::new("/usr/bin/fd").exists() {
        let fd_out = Command::new("fd")
            .current_dir(&dir.path)
            .args(["-e", "gd", "-0"])
            .output()
            .expect("run fd");
        assert!(fd_out.status.success());
        let out_fd = dir.run(&["outline", "--json"], Some(&fd_out.stdout));
        assert_eq!(out_fd.status.code(), Some(0));
        // 12 files * 2 blocks each = 24 JSONL lines
        assert_eq!(stdout_str(&out_fd).lines().count(), 24);
    }
}

#[test]
fn test_color_modes_agent_vs_tty() {
    let dir = TempDir::new("color_modes");
    dir.write("enemy.gd", SAMPLE_GD);
    dir.write("enemy.tscn", SAMPLE_TSCN);

    // 1. Default when piped / invoked by an Agent (non-TTY): NO ANSI escapes
    let out_auto = dir.run(&["locate", "enemy.gd:40", "enemy.tscn:21"], None);
    assert_eq!(out_auto.status.code(), Some(0));
    assert!(!stdout_str(&out_auto).contains('\x1b'));

    // 2. CLICOLOR_FORCE=1 on locate: highlights header (cyan), line range (yellow),
    //    tree connectors (dim), and matches (green)
    let out_locate_color = dir.run_with_env(
        &["locate", "enemy.gd:40", "enemy.tscn:21"],
        None,
        &[("CLICOLOR_FORCE", "1")],
    );
    assert_eq!(out_locate_color.status.code(), Some(0));
    let loc_s = stdout_str(&out_locate_color);
    assert!(loc_s.contains("\x1b[1;36m=== enemy.gd ===\x1b[0m"));
    assert!(loc_s.contains("\x1b[33m35-41\x1b[0m"));
    assert!(loc_s.contains("\x1b[1;32m[matches: 40]\x1b[0m"));
    assert!(loc_s.contains("\x1b[2m└── \x1b[0mPivot"));
    assert!(loc_s.contains("\x1b[33m20-21\x1b[0m"));

    // 3. CLICOLOR_FORCE=1 on read: highlights header, range, and [folded], never raw code body
    let out_read_color = dir.run_with_env(
        &[
            "read",
            "--block-bytes=100",
            "enemy.gd:35-41",
            "enemy.gd:6",
        ],
        None,
        &[("CLICOLOR_FORCE", "1")],
    );
    assert_eq!(out_read_color.status.code(), Some(0));
    let read_s = stdout_str(&out_read_color);
    assert!(read_s.contains(
        "\x1b[1;36m=== enemy.gd:\x1b[0m\x1b[33m35-41\x1b[0m\x1b[1;36m (7 lines, 116 bytes, \x1b[0m\x1b[1;35mfolded\x1b[0m\x1b[1;36m) ===\x1b[0m\n@rpc(\"any_peer\") ...\n"
    ));
    assert!(read_s.contains("\x1b[1;36m=== enemy.gd:\x1b[0m\x1b[33m6\x1b[0m\x1b[1;36m (1 line) ===\x1b[0m\nsignal died(killer: Node)\n"));

    // 4. NO_COLOR takes precedence over CLICOLOR_FORCE
    let out_no_color = dir.run_with_env(
        &["locate", "enemy.gd:40"],
        None,
        &[("CLICOLOR_FORCE", "1"), ("NO_COLOR", "1")],
    );
    assert_eq!(out_no_color.status.code(), Some(0));
    assert!(!stdout_str(&out_no_color).contains('\x1b'));

    // 5. --json must NEVER emit ANSI codes even with CLICOLOR_FORCE=1
    let out_json_color = dir.run_with_env(
        &["outline", "--json", "enemy.gd"],
        None,
        &[("CLICOLOR_FORCE", "1")],
    );
    assert_eq!(out_json_color.status.code(), Some(0));
    assert!(!stdout_str(&out_json_color).contains('\x1b'));
}

#[test]
fn test_b1_b5_c3_utf8_escape_bom_and_non_utf8_resilience() {
    let dir = TempDir::new("utf8_bom_resilience");

    // B1: backslash followed by multi-byte UTF-8 inside quoted attribute must NOT panic
    let tscn = "\
[gd_scene format=3]

[ext_resource type=\"Texture2D\" path=\"res://图\\名.png\" id=\"1_a\"]

[node name=\"Root\" type=\"Node2D\"]
";
    dir.write("unicode_escape.tscn", tscn);
    let out = dir.run(&["outline", "unicode_escape.tscn"], None);
    assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr_str(&out));
    assert!(stdout_str(&out).contains("Root (Node2D)"));
    assert!(stdout_str(&out).contains("res://图\\名.png"));

    // B5: UTF-8 BOM must not drop first declaration or [gd_scene]
    let bom_gd = "\u{feff}extends Node\n\nfunc foo():\n\tpass\n";
    dir.write("bom.gd", bom_gd);
    let out_bom_gd = dir.run(&["outline", "bom.gd"], None);
    assert_eq!(out_bom_gd.status.code(), Some(0));
    assert!(stdout_str(&out_bom_gd).contains("1       extends Node"));
    assert!(stdout_str(&out_bom_gd).contains("3-4     func foo()"));

    let bom_tscn = "\u{feff}[gd_scene format=3]\n\n[node name=\"Root\" type=\"Node\"]\n";
    dir.write("bom.tscn", bom_tscn);
    let out_bom_tscn = dir.run(&["outline", "bom.tscn"], None);
    assert_eq!(out_bom_tscn.status.code(), Some(0));
    assert!(stdout_str(&out_bom_tscn).contains("[gd_scene] format=3"));

    // C3: non-UTF-8 bytes in .gd should still parse lossily for outline/locate
    let mut raw_gd = b"extends Node\n# ".to_vec();
    raw_gd.extend_from_slice(&[0xff, 0xfe]);
    raw_gd.extend_from_slice(b"\nfunc ok() -> void:\n\tpass\n");
    fs::write(dir.path.join("latin.gd"), &raw_gd).expect("write raw bytes");
    let out_raw = dir.run(&["outline", "latin.gd"], None);
    assert_eq!(
        out_raw.status.code(),
        Some(0),
        "stderr: {}",
        stderr_str(&out_raw)
    );
    assert!(stdout_str(&out_raw).contains("func ok() -> void"));
}

#[test]
fn test_b2_unicode_identifiers_and_f4_export_group_attach() {
    let dir = TempDir::new("unicode_ident_and_export_group");
    let gd = "\
extends Node

const 命中_卡帧帧数: int = 16
var _体力: float = 100.0
signal 角色死亡(原因: String)

## Multi-line doc comment
@export_group(\"Stats\")
@export_range(0, 100)
@export var health: int = 100

func 计算伤害(基础值: int) -> int:
\treturn 基础值
";
    dir.write("cn.gd", gd);

    let out = dir.run(&["outline", "--json", "cn.gd"], None);
    assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr_str(&out));
    let text = stdout_str(&out);
    assert!(text.contains("\"name\":\"命中_卡帧帧数\""));
    assert!(text.contains("\"name\":\"_体力\""));
    assert!(text.contains("\"name\":\"角色死亡\""));
    assert!(text.contains("\"name\":\"计算伤害\""));
    // F4: doc comment + @export_group + @export_range + @export var attached as lines 7-10
    assert!(
        text.contains("\"start_line\":7,\"end_line\":10"),
        "expected health block to cover lines 7-10, got:\n{text}"
    );
    assert!(text.contains("\"signature\":\"@export_range @export var health: int\""));
}

#[test]
fn test_b3_tscn_locate_fallback_order_and_b4_overlapping_matches() {
    let dir = TempDir::new("tscn_order_and_overlap");
    let tscn = "\
[gd_scene format=3]

[node name=\"Player\" type=\"CharacterBody2D\"]
position = Vector2(0, 0)

[node name=\"Visual\" type=\"Node2D\" parent=\".\"]

";
    dir.write("scene.tscn", tscn);

    // Line 2 is blank, 3-4 is Player, 5 is blank, 6 is Visual.
    // Separate blank-only ranges emit `blank` in file order around tree nodes:
    let out = dir.run(
        &[
            "locate",
            "scene.tscn:2",
            "scene.tscn:3-4",
            "scene.tscn:5",
            "scene.tscn:6",
        ],
        None,
    );
    assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr_str(&out));
    let text = stdout_str(&out);
    let pos_2 = text.find("2       blank").expect("line 2 blank");
    let pos_player = text.find("3-4     Player").expect("Player node");
    let pos_5 = text.find("5       blank").expect("line 5 blank");
    let pos_visual = text.find("6       └── Visual").expect("Visual child");
    assert!(
        pos_2 < pos_player && pos_player < pos_5 && pos_5 < pos_visual,
        "fallback lines out of file order:\n{text}"
    );
    // Combined span 2-6 ignores blank gaps 2 and 5:
    let out_span = dir.run(&["locate", "scene.tscn:2-6"], None);
    assert_eq!(out_span.status.code(), Some(0));
    let span_text = stdout_str(&out_span);
    assert!(!span_text.contains("blank"), "unexpected blank:\n{span_text}");
    assert!(!span_text.contains("text"), "unexpected text:\n{span_text}");

    // B4: overlapping/nested match ranges must merge
    dir.write(
        "m.gd",
        "extends Node\n\nfunc f():\n\tvar a = 1\n\tvar b = 2\n\tvar c = 3\n",
    );
    let out_m = dir.run(&["locate", "m.gd:4", "m.gd:4", "m.gd:5", "m.gd:4-5"], None);
    assert_eq!(out_m.status.code(), Some(0));
    let m_text = stdout_str(&out_m);
    assert!(
        m_text.contains("[matches: 4-5]"),
        "expected merged [matches: 4-5], got:\n{m_text}"
    );
    assert!(!m_text.contains("4, 4-5"));
}

#[test]
fn test_f1_read_byte_budgets() {
    let dir = TempDir::new("read_byte_budgets");
    let long_line = format!("data = \"{}\"\n", "x".repeat(500));
    let content = format!("short_a = 1\n{long_line}short_b = 2\n");
    dir.write("big.tres", &content);

    // --block-bytes folds the 1-line 500+ byte block while keeping short lines
    let out = dir.run(
        &[
            "read",
            "--block-bytes",
            "100",
            "big.tres:1",
            "big.tres:2",
            "big.tres:3",
        ],
        None,
    );
    assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr_str(&out));
    let text = stdout_str(&out);
    assert!(text.contains("=== big.tres:1 (1 line) ===\nshort_a = 1\n"));
    let expected_preview = format!("data = \"{}...", "x".repeat(149));
    assert_eq!(expected_preview.chars().count(), 160);
    assert!(
        text.contains(&format!(
            "=== big.tres:2 (1 line, 510 bytes, folded) ===\n{expected_preview}\n"
        )),
        "got:\n{text}"
    );
    assert!(text.contains("=== big.tres:3 (1 line) ===\nshort_b = 2\n"));

    // --total-bytes strictly bounds ALL stdout bytes (headers + bodies + folded preview/summary)
    // When 1 span remains and the folded header + 1-line preview fits, emit it
    let out_tot_fit = dir.run(
        &[
            "read",
            "--total-bytes",
            "260",
            "big.tres:1",
            "big.tres:2",
        ],
        None,
    );
    assert_eq!(out_tot_fit.status.code(), Some(0));
    let tot_fit_text = stdout_str(&out_tot_fit);
    assert!(
        tot_fit_text.len() <= 260,
        "stdout exceeded 260 bytes ({}):\n{tot_fit_text}",
        tot_fit_text.len()
    );
    assert!(tot_fit_text.contains("=== big.tres:1 (1 line) ===\nshort_a = 1\n"));
    assert!(
        tot_fit_text.contains(&format!(
            "=== big.tres:2 (1 line, 510 bytes, folded) ===\n{expected_preview}\n"
        )),
        "got:\n{tot_fit_text}"
    );

    // When 1 span remains but the preview doesn't fit, fall back to [folded] summary
    let out_tot = dir.run(
        &[
            "read",
            "--total-bytes",
            "120",
            "big.tres:1",
            "big.tres:2",
        ],
        None,
    );
    assert_eq!(out_tot.status.code(), Some(0));
    let tot_text = stdout_str(&out_tot);
    assert!(
        tot_text.len() <= 120,
        "stdout exceeded 120 bytes ({}):\n{tot_text}",
        tot_text.len()
    );
    assert!(tot_text.contains("=== big.tres:1 (1 line) ===\nshort_a = 1\n"));
    assert!(
        tot_text.contains("[folded] 1 remaining span omitted (total_bytes=120)"),
        "got:\n{tot_text}"
    );

    // --total-bytes collapses multiple remaining spans into a single summary line within budget
    let out_many = dir.run(
        &[
            "read",
            "--total-bytes",
            "110",
            "big.tres:1",
            "big.tres:3",
            "big.tres:3",
            "big.tres:3",
        ],
        None,
    );
    assert_eq!(out_many.status.code(), Some(0));
    let many_text = stdout_str(&out_many);
    assert!(
        many_text.len() <= 110,
        "stdout exceeded 110 bytes ({}):\n{many_text}",
        many_text.len()
    );
    assert!(many_text.contains("=== big.tres:1 (1 line) ===\nshort_a = 1\n"));
    assert!(
        many_text.contains("[folded] 3 remaining spans omitted (total_bytes=110)"),
        "got:\n{many_text}"
    );
    assert_eq!(many_text.matches("[folded]").count(), 1);

    // Tiny budget (20 B): even the summary doesn't fit, so stdout is strictly <= 20 B
    let out_tiny = dir.run(
        &[
            "read",
            "--total-bytes",
            "20",
            "big.tres:1",
            "big.tres:2",
        ],
        None,
    );
    assert_eq!(out_tiny.status.code(), Some(0));
    assert!(
        out_tiny.stdout.len() <= 20,
        "stdout exceeded 20 bytes ({}): {:?}",
        out_tiny.stdout.len(),
        stdout_str(&out_tiny)
    );

    // Even when per-block folding triggers on every span, total stdout stays strictly <= budget
    let out_folded_budget = dir.run(
        &[
            "read",
            "--block-bytes",
            "10",
            "--total-bytes",
            "150",
            "big.tres:2",
            "big.tres:2",
            "big.tres:2",
            "big.tres:2",
        ],
        None,
    );
    assert_eq!(out_folded_budget.status.code(), Some(0));
    let fb_text = stdout_str(&out_folded_budget);
    assert!(
        fb_text.len() <= 150,
        "output exceeded hard budget bound: {} bytes\n{fb_text}",
        fb_text.len()
    );
    assert!(
        fb_text.contains("remaining spans omitted (total_bytes=150)"),
        "expected folded lines to be bounded by total_bytes, got:\n{fb_text}"
    );
}

#[test]
fn test_nested_inner_classes_and_pass_only_inner_class() {
    let dir = TempDir::new("nested_inner_classes");
    let gd = "\
extends Node

class EmptyState:
\tpass

class Outer extends RefCounted:
\tclass Inner:
\t\tfunc deep() -> void:
\t\t\tpass
\tfunc shallow() -> void:
\t\tpass
";
    dir.write("nested.gd", gd);

    let out = dir.run(&["outline", "nested.gd"], None);
    assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr_str(&out));
    let expected = "\
=== nested.gd ===
  1       extends Node
  3-4     class EmptyState
  6       class Outer extends RefCounted
  7       ├── class Inner
  8-9     │   └── func deep() -> void
  10-11   └── func shallow() -> void
";
    assert_eq!(stdout_str(&out), expected);

    // Sparse locate on deep() shows Outer -> Inner -> deep()
    let loc = dir.run(&["locate", "nested.gd:9"], None);
    assert_eq!(loc.status.code(), Some(0));
    let expected_loc = "\
=== nested.gd ===
          class Outer extends RefCounted
          └── class Inner
  8-9         └── func deep() -> void  [matches: 9]
                  9: pass
";
    assert_eq!(stdout_str(&loc), expected_loc);

    // JSONL includes multi-level scope for nested inner class members
    let loc_json = dir.run(&["locate", "--json", "nested.gd:9"], None);
    assert_eq!(loc_json.status.code(), Some(0));
    assert_eq!(
        stdout_str(&loc_json).trim(),
        r#"{"block":{"range":{"file":"nested.gd","start_line":8,"end_line":9},"kind":"function","name":"deep","scope":["Outer","Inner"],"signature":"func deep() -> void"},"matches":[{"start_line":9,"end_line":9}]}"#
    );
}

#[test]
fn test_inner_class_standalone_extends() {
    let dir = TempDir::new("inner_class_extends");
    let gd = "\
extends RefCounted

## Iterator that wraps around.
class WrappingIterator:
\textends RefCounted

\tvar _idx: int = -1

\tfunc next() -> String:
\t\treturn \"\"

class EmptyExtends:
\textends Resource
";
    dir.write("iter.gd", gd);

    let out = dir.run(&["outline", "iter.gd"], None);
    assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr_str(&out));
    let expected = "\
=== iter.gd ===
  1       extends RefCounted
  3-5     class WrappingIterator extends RefCounted
  7       ├── var _idx: int
  9-10    └── func next() -> String
  12-13   class EmptyExtends extends Resource
";
    assert_eq!(stdout_str(&out), expected);

    // Locating the standalone extends line (line 5) maps to the inner_class block, not text
    let loc = dir.run(&["locate", "iter.gd:5"], None);
    assert_eq!(loc.status.code(), Some(0));
    let expected_loc = "\
=== iter.gd ===
  3-5     class WrappingIterator extends RefCounted  [matches: 5]
          5: extends RefCounted
";
    assert_eq!(stdout_str(&loc), expected_loc);
}

#[test]
fn test_f2_sub_resource_script_and_f3_res_paths() {
    let dir = TempDir::new("sub_res_and_res_paths");
    dir.write("project.godot", "[application]\nconfig/name=\"Test\"\n");
    dir.write(
        "game/player.tscn",
        "\
[gd_scene format=3]

[ext_resource type=\"Script\" path=\"res://game/hit_feedback.gd\" id=\"1_hf\"]

[sub_resource type=\"Resource\" id=\"Resource_hf\"]
script = ExtResource(\"1_hf\")

[node name=\"Player\" type=\"Node2D\"]
",
    );
    dir.write(
        "game/hit_feedback.gd",
        "extends Resource\n\nfunc hit():\n\tpass\n",
    );

    // F2: sub_resource signature includes resolved script path
    let out = dir.run(&["outline", "res://game/player.tscn"], None);
    assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr_str(&out));
    let text = stdout_str(&out);
    // F3: res:// resolved to relative path in output
    assert!(text.contains("=== game/player.tscn ==="), "got:\n{text}");
    assert!(
        text.contains(
            "[sub_resource] Resource (id=\"Resource_hf\") script=res://game/hit_feedback.gd"
        ),
        "got:\n{text}"
    );

    // F3: res:// in locate (with :line:col) and read
    let loc = dir.run(&["locate", "res://game/hit_feedback.gd:3:5"], None);
    assert_eq!(loc.status.code(), Some(0), "stderr: {}", stderr_str(&loc));
    assert!(stdout_str(&loc).contains("=== game/hit_feedback.gd ==="));
    assert!(stdout_str(&loc).contains("func hit()"));

    let rd = dir.run(&["read", "res://game/hit_feedback.gd:3-4"], None);
    assert_eq!(rd.status.code(), Some(0), "stderr: {}", stderr_str(&rd));
    assert!(stdout_str(&rd).contains("=== game/hit_feedback.gd:3-4 (2 lines) ==="));
}

#[test]
fn test_c1_empty_stdin_and_c2_unclosed_bracket_resync() {
    let dir = TempDir::new("empty_stdin_and_resync");

    // C1: empty piped stdin returns 0 consistently across outline, locate, read
    let out_o = dir.run(&["outline"], Some(b""));
    assert_eq!(out_o.status.code(), Some(0));
    let out_l = dir.run(&["locate"], Some(b""));
    assert_eq!(out_l.status.code(), Some(0));
    let out_r = dir.run(&["read"], Some(b""));
    assert_eq!(out_r.status.code(), Some(0));

    // C2: unclosed bracket in one function must not swallow subsequent top-level functions
    let broken = "\
extends Node

func broken():
\tvar x = (1 + 2

func second():
\tpass

func third():
\tpass
";
    dir.write("broken.gd", broken);
    let out_b = dir.run(&["outline", "broken.gd"], None);
    assert_eq!(out_b.status.code(), Some(0));
    let b_text = stdout_str(&out_b);
    assert!(b_text.contains("func broken()"), "got:\n{b_text}");
    assert!(b_text.contains("func second()"), "got:\n{b_text}");
    assert!(b_text.contains("func third()"), "got:\n{b_text}");
}

#[test]
fn test_inherited_tscn_virtual_ancestors_and_scopes() {
    let dir = TempDir::new("inherited_tscn");
    let tutor = "\
[gd_scene load_steps=4 format=3]

[ext_resource type=\"PackedScene\" path=\"res://base_level.tscn\" id=\"1_base\"]
[ext_resource type=\"PackedScene\" path=\"res://time_fruit.tscn\" id=\"2_fruit\"]

[node name=\"Tutor01\" instance=ExtResource(\"1_base\")]

[node name=\"TimeFruit\" parent=\"World\" instance=ExtResource(\"2_fruit\")]
position = Vector2(100, 200)

[node name=\"TutorMeteor\" type=\"Node2D\" parent=\"World\"]
position = Vector2(300, 400)
";
    dir.write("tutor_01.tscn", tutor);

    // 1. outline text mode synthesizes virtual `World` ancestor with blank range column
    let out = dir.run(&["outline", "tutor_01.tscn"], None);
    assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr_str(&out));
    let expected_outline = "\
=== tutor_01.tscn ===
  1       [gd_scene] format=3
  6       Tutor01 (instance=res://base_level.tscn)
          └── World
  8-9         ├── TimeFruit (instance=res://time_fruit.tscn)
  11-12       └── TutorMeteor (Node2D)
";
    assert_eq!(stdout_str(&out), expected_outline);

    // 2. outline --json emits ONLY real blocks (no fake World block) with full `scope`
    let out_json = dir.run(&["outline", "--json", "tutor_01.tscn"], None);
    assert_eq!(out_json.status.code(), Some(0));
    let json_text = stdout_str(&out_json);
    let json_lines: Vec<&str> = json_text.lines().collect();
    assert_eq!(json_lines.len(), 6);
    assert_eq!(
        json_lines[4],
        r#"{"range":{"file":"tutor_01.tscn","start_line":8,"end_line":9},"kind":"node","name":"TimeFruit","scope":["Tutor01","World"],"signature":"TimeFruit (instance=res://time_fruit.tscn)"}"#
    );
    assert_eq!(
        json_lines[5],
        r#"{"range":{"file":"tutor_01.tscn","start_line":11,"end_line":12},"kind":"node","name":"TutorMeteor","scope":["Tutor01","World"],"signature":"TutorMeteor (Node2D)"}"#
    );

    // 3. locate text mode shows sparse virtual ancestor chain, and locate --json includes `scope`
    let loc = dir.run(&["locate", "tutor_01.tscn:9"], None);
    assert_eq!(loc.status.code(), Some(0));
    let expected_loc = "\
=== tutor_01.tscn ===
          Tutor01
          └── World
  8-9         └── TimeFruit (instance=res://time_fruit.tscn)  [matches: 9]
                  9: position = Vector2(100, 200)
";
    assert_eq!(stdout_str(&loc), expected_loc);

    let loc_json = dir.run(&["locate", "--json", "tutor_01.tscn:9"], None);
    assert_eq!(loc_json.status.code(), Some(0));
    assert_eq!(
        stdout_str(&loc_json).trim(),
        r#"{"block":{"range":{"file":"tutor_01.tscn","start_line":8,"end_line":9},"kind":"node","name":"TimeFruit","scope":["Tutor01","World"],"signature":"TimeFruit (instance=res://time_fruit.tscn)"},"matches":[{"start_line":9,"end_line":9}]}"#
    );

    // 4. locate across blank line 7 omits the blank gap; explicit blank-only range flushes `blank` before virtual `World`
    let loc_gap = dir.run(&["locate", "tutor_01.tscn:6-9"], None);
    assert_eq!(loc_gap.status.code(), Some(0));
    let expected_gap = "\
=== tutor_01.tscn ===
  6       Tutor01 (instance=res://base_level.tscn)  [matches: 6]
          6: [node name=\"Tutor01\" instance=ExtResource(\"1_base\")]
          └── World
  8-9         └── TimeFruit (instance=res://time_fruit.tscn)  [matches: 8-9]
                  8: [node name=\"TimeFruit\" parent=\"World\" instance=ExtResource(\"2_fruit\")]
                  9: position = Vector2(100, 200)
";
    assert_eq!(stdout_str(&loc_gap), expected_gap);

    let loc_explicit_blank = dir.run(
        &[
            "locate",
            "tutor_01.tscn:6",
            "tutor_01.tscn:7",
            "tutor_01.tscn:8-9",
        ],
        None,
    );
    assert_eq!(loc_explicit_blank.status.code(), Some(0));
    let expected_explicit_blank = "\
=== tutor_01.tscn ===
  6       Tutor01 (instance=res://base_level.tscn)  [matches: 6]
          6: [node name=\"Tutor01\" instance=ExtResource(\"1_base\")]
  7       blank  [matches: 7]
          └── World
  8-9         └── TimeFruit (instance=res://time_fruit.tscn)  [matches: 8-9]
                  8: [node name=\"TimeFruit\" parent=\"World\" instance=ExtResource(\"2_fruit\")]
                  9: position = Vector2(100, 200)
";
    assert_eq!(stdout_str(&loc_explicit_blank), expected_explicit_blank);

    // 5. Multi-segment virtual ancestors + mixed local/virtual parents + sibling ordering
    let deep = "\
[gd_scene format=3]

[node name=\"Level\" type=\"Node2D\"]

[node name=\"Chest\" type=\"Node2D\" parent=\"World/RoomA\"]
[node name=\"Key\" type=\"Node2D\" parent=\"World/RoomA/Chest\"]
[node name=\"HUD\" type=\"CanvasLayer\" parent=\".\"]
[node name=\"Door\" type=\"Node2D\" parent=\"World\"]
[node name=\"Muzzle\" parent=\"HUD/Weapon\"]
";
    dir.write("deep.tscn", deep);

    let out_deep = dir.run(&["outline", "deep.tscn"], None);
    assert_eq!(
        out_deep.status.code(),
        Some(0),
        "stderr: {}",
        stderr_str(&out_deep)
    );
    let expected_deep = "\
=== deep.tscn ===
  1       [gd_scene] format=3
  3       Level (Node2D)
          ├── World
          │   ├── RoomA
  5       │   │   └── Chest (Node2D)
  6       │   │       └── Key (Node2D)
  8       │   └── Door (Node2D)
  7       └── HUD (CanvasLayer)
              └── Weapon
  9               └── Muzzle (override)
";
    assert_eq!(stdout_str(&out_deep), expected_deep);

    let out_deep_json = dir.run(&["outline", "--json", "deep.tscn"], None);
    assert_eq!(out_deep_json.status.code(), Some(0));
    let deep_json = stdout_str(&out_deep_json);
    assert!(deep_json.contains(r#""name":"Chest","scope":["Level","World","RoomA"]"#));
    assert!(deep_json.contains(r#""name":"Key","scope":["Level","World","RoomA","Chest"]"#));
    assert!(deep_json.contains(r#""name":"HUD","scope":["Level"]"#));
    assert!(deep_json.contains(r#""name":"Door","scope":["Level","World"]"#));
    assert!(deep_json.contains(r#""name":"Muzzle","scope":["Level","HUD","Weapon"]"#));
}

#[test]
fn test_locate_preview() {
    let dir = TempDir::new("locate_preview");

    // 1. Flat .gd file with multiple matches in one block + single match
    let gd = "\
extends Node

func alpha() -> void:
\tvar x := 1
\tvar y := 2
\tprint(x + y)

class Inner:
\tfunc first() -> void:
\t\treturn
\tfunc second() -> void:
\t\tvar z := 42
";
    dir.write("sample.gd", gd);

    // Flat & tree (inner class) default preview
    let out = dir.run(&["locate", "sample.gd:4", "sample.gd:6", "sample.gd:10", "sample.gd:12"], None);
    assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr_str(&out));
    let expected = "\
=== sample.gd ===
  3-6     func alpha() -> void  [matches: 4, 6]
          4: var x := 1
          6: print(x + y)
          class Inner
  9-10    ├── func first() -> void  [matches: 10]
          │   10: return
  11-12   └── func second() -> void  [matches: 12]
              12: var z := 42
";
    assert_eq!(stdout_str(&out), expected);

    // 2. Preview caps >10 matched lines per block with omission notice
    let mut big = String::from("extends Node\n\nfunc many() -> void:\n");
    for i in 1..=15 {
        big.push_str(&format!("\tvar v{i} := {i}\n"));
    }
    dir.write("big.gd", &big);
    let out_big = dir.run(&["locate", "big.gd:4-18"], None);
    assert_eq!(out_big.status.code(), Some(0));
    let big_text = stdout_str(&out_big);
    assert!(big_text.contains("4: var v1 := 1"), "got:\n{big_text}");
    assert!(big_text.contains("13: var v10 := 10"), "got:\n{big_text}");
    assert!(!big_text.contains("14: var v11 := 11"), "got:\n{big_text}");
    assert!(
        big_text.contains("... (+5 more matched lines)"),
        "got:\n{big_text}"
    );
}

#[test]
fn test_outline_tscn_dedup_and_sub_resource_folding() {
    let dir = TempDir::new("outline_tscn_fold");
    let tscn = "\
[gd_scene load_steps=10 format=3]

[ext_resource type=\"Script\" path=\"res://shooter.gd\" id=\"1_sc\"]
[ext_resource type=\"PackedScene\" path=\"res://bullet.tscn\" id=\"2_bul\"]
[ext_resource type=\"Script\" path=\"res://ai_comp.gd\" id=\"3_ai\"]
[ext_resource type=\"Texture2D\" path=\"res://sprite.png\" id=\"4_tex\"]
[ext_resource type=\"AudioStream\" path=\"res://fire.wav\" id=\"5_sfx\"]

[sub_resource type=\"CircleShape2D\" id=\"Circle_1\"]
radius = 16.0

[sub_resource type=\"Resource\" id=\"Res_ai\"]
script = ExtResource(\"3_ai\")
range = 200.0

[sub_resource type=\"Animation\" id=\"Anim_1\"]
length = 0.5

[sub_resource type=\"CircleShape2D\" id=\"Circle_2\"]
radius = 8.0

[node name=\"Shooter\" type=\"CharacterBody2D\"]
script = ExtResource(\"1_sc\")

[node name=\"Muzzle\" parent=\".\" instance=ExtResource(\"2_bul\")]
";
    dir.write("shooter.tscn", tscn);

    // Text mode:
    // - 1_sc, 2_bul, 3_ai are inlined (by Shooter, Muzzle, Res_ai) -> omitted
    // - 4_tex, 5_sfx are un-inlined (<= 8) -> kept verbatim
    // - Circle_1, Anim_1, Circle_2 are pure-data sub_resources -> folded at first pure-data pos (line 9..20)
    // - Res_ai is scripted sub_resource -> kept verbatim
    let out = dir.run(&["outline", "shooter.tscn"], None);
    assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr_str(&out));
    let expected = "\
=== shooter.tscn ===
  1       [gd_scene] format=3
  6       [ext_resource] 4_tex (Texture2D) -> res://sprite.png
  7       [ext_resource] 5_sfx (AudioStream) -> res://fire.wav
  9-20    [sub_resource] 2 CircleShape2D, 1 Animation (folded)
  12-14   [sub_resource] Resource (id=\"Res_ai\") script=res://ai_comp.gd
  22-23   Shooter (CharacterBody2D) script=res://shooter.gd
  25      └── Muzzle (instance=res://bullet.tscn)
";
    assert_eq!(stdout_str(&out), expected);

    // JSON mode remains 100% lossless: 1 gd_scene + 5 ext_resource + 4 sub_resource + 2 node = 12 blocks
    let out_json = dir.run(&["outline", "--json", "shooter.tscn"], None);
    assert_eq!(out_json.status.code(), Some(0));
    let json_text = stdout_str(&out_json);
    assert_eq!(json_text.lines().count(), 12);
    assert!(json_text.contains(r#""kind":"ext_resource","name":"1_sc""#));
    assert!(json_text.contains(r#""kind":"ext_resource","name":"4_tex""#));
    assert!(json_text.contains(r#""kind":"sub_resource","name":"Circle_1""#));
    assert!(json_text.contains(r#""kind":"sub_resource","name":"Res_ai""#));
    assert!(!json_text.contains("(folded)"));
}

#[test]
fn test_outline_tres_ext_resource_threshold_and_folding() {
    let dir = TempDir::new("outline_tres_fold");

    // 1. Exactly 8 non-inlined ext_resources (+ 1 inlined script) -> NOT folded
    let mut eight_tres = String::from("[gd_resource type=\"SpriteFrames\" format=3]\n\n");
    eight_tres.push_str("[ext_resource type=\"Script\" path=\"res://frames.gd\" id=\"1_sc\"]\n");
    for i in 1..=8 {
        eight_tres.push_str(&format!(
            "[ext_resource type=\"Texture2D\" path=\"res://f{i}.png\" id=\"{i}_t\"]\n"
        ));
    }
    eight_tres.push_str("\n[resource]\nscript = ExtResource(\"1_sc\")\n");
    dir.write("eight.tres", &eight_tres);

    let out8 = dir.run(&["outline", "eight.tres"], None);
    assert_eq!(out8.status.code(), Some(0), "stderr: {}", stderr_str(&out8));
    let text8 = stdout_str(&out8);
    assert!(!text8.contains("(folded)"), "8 ext_resources should not fold:\n{text8}");
    assert!(
        !text8.contains("[ext_resource] 1_sc"),
        "inlined script should be deduped:\n{text8}"
    );
    assert!(text8.contains("[ext_resource] 1_t (Texture2D) -> res://f1.png"));
    assert!(text8.contains("[ext_resource] 8_t (Texture2D) -> res://f8.png"));

    // 2. 10 non-inlined ext_resources (mixed types) + 1 inlined script + 3 pure-data sub_resources -> BOTH folded
    let mut big_tres = String::from("[gd_resource type=\"SpriteFrames\" format=3]\n\n");
    big_tres.push_str("[ext_resource type=\"Script\" path=\"res://frames.gd\" id=\"0_sc\"]\n");
    for i in 1..=6 {
        big_tres.push_str(&format!(
            "[ext_resource type=\"Texture2D\" path=\"res://tex{i}.png\" id=\"t{i}\"]\n"
        ));
    }
    for i in 1..=2 {
        big_tres.push_str(&format!(
            "[ext_resource type=\"Shader\" path=\"res://sh{i}.gdshader\" id=\"s{i}\"]\n"
        ));
    }
    for i in 1..=2 {
        big_tres.push_str(&format!(
            "[ext_resource type=\"AudioStream\" path=\"res://au{i}.wav\" id=\"a{i}\"]\n"
        ));
    }
    big_tres.push_str("\n[sub_resource type=\"AtlasTexture\" id=\"Atlas_1\"]\n");
    big_tres.push_str("[sub_resource type=\"AtlasTexture\" id=\"Atlas_2\"]\n");
    big_tres.push_str("[sub_resource type=\"Curve\" id=\"Curve_1\"]\n");
    big_tres.push_str("\n[resource]\nscript = ExtResource(\"0_sc\")\n");
    dir.write("big.tres", &big_tres);

    let out_big = dir.run(&["outline", "big.tres"], None);
    assert_eq!(out_big.status.code(), Some(0), "stderr: {}", stderr_str(&out_big));
    // Line 1: [gd_resource]
    // Line 3: 0_sc (deduped)
    // Lines 4-13: 6 Texture2D, 2 AudioStream, 2 Shader (sorted desc count then alpha)
    // Lines 15-17: 2 AtlasTexture, 1 Curve
    // Lines 19-20: [resource]
    let expected_big = "\
=== big.tres ===
  1       [gd_resource] type=\"SpriteFrames\" format=3
  4-13    [ext_resource] 6 Texture2D, 2 AudioStream, 2 Shader (folded)
  15-17   [sub_resource] 2 AtlasTexture, 1 Curve (folded)
  19-20   [resource] script=res://frames.gd
";
    assert_eq!(stdout_str(&out_big), expected_big);

    // 3. JSON mode on big.tres remains 100% lossless: 1 + 11 + 3 + 1 = 16 blocks
    let out_big_json = dir.run(&["outline", "--json", "big.tres"], None);
    assert_eq!(out_big_json.status.code(), Some(0));
    let big_json = stdout_str(&out_big_json);
    assert_eq!(big_json.lines().count(), 16);
    assert!(big_json.contains(r#""kind":"ext_resource","name":"0_sc""#));
    assert!(big_json.contains(r#""kind":"sub_resource","name":"Atlas_1""#));
    assert!(!big_json.contains("(folded)"));
}

#[test]
fn test_locate_and_read_preview_truncation_160_chars() {
    let dir = TempDir::new("preview_trunc_160");

    // 1. locate truncates >160-char ASCII and multi-byte UTF-8 preview lines to 160 chars with "..."
    //    while keeping <=160-char lines untouched.
    let exact_160 = "a".repeat(160);
    let long_ascii = format!("tile_map_data = PackedByteArray({})", "1, ".repeat(100));
    let long_utf8 = format!("label = \"{}\"", "汉".repeat(200));
    let tres = format!(
        "[gd_resource type=\"Resource\" format=3]\n\n[resource]\nexact = \"{exact_160}\"\n{long_ascii}\n{long_utf8}\nshort = 1\n"
    );
    dir.write("data.tres", &tres);

    let out_loc = dir.run(&["locate", "data.tres:4-7"], None);
    assert_eq!(out_loc.status.code(), Some(0), "stderr: {}", stderr_str(&out_loc));
    let loc_text = stdout_str(&out_loc);
    let preview_lines: Vec<&str> = loc_text
        .lines()
        .filter(|l| {
            l.split_whitespace()
                .next()
                .is_some_and(|tok| tok.ends_with(':') && tok[..tok.len() - 1].chars().all(|c| c.is_ascii_digit()))
        })
        .collect();
    assert_eq!(preview_lines.len(), 4, "got:\n{loc_text}");

    fn extract_body(line: &str) -> &str {
        line.split_once(": ").unwrap().1
    }
    // Line 4: `exact = "` (9) + 160 + `"` (1) = 170 chars -> truncated to 160 chars
    let p4 = extract_body(preview_lines[0]);
    assert_eq!(p4.chars().count(), 160);
    assert!(p4.ends_with("..."), "p4: {p4}");
    // Line 5: long ASCII data line -> truncated to 160 chars
    let p5 = extract_body(preview_lines[1]);
    assert_eq!(p5.chars().count(), 160);
    assert!(p5.starts_with("tile_map_data = PackedByteArray("));
    assert!(p5.ends_with("..."), "p5: {p5}");
    // Line 6: long UTF-8 line -> safely truncated to 160 chars
    let p6 = extract_body(preview_lines[2]);
    assert_eq!(p6.chars().count(), 160);
    assert!(p6.starts_with("label = \"汉"));
    assert!(p6.ends_with("..."), "p6: {p6}");
    // Line 7: short line -> untouched
    assert_eq!(extract_body(preview_lines[3]), "short = 1");

    // 2. read folded preview edge cases:
    //    - leading blank line skipped
    //    - multi-line block with 158-char first line truncated to 160 chars with "..."
    //    - all-blank block renders "..."
    let edge_file = format!(
        "\n\tfirst_non_empty = 1\nsecond = 2\n{}\nnext_line = 3\n\n\n\n\n\n",
        "z".repeat(158)
    );
    dir.write("edge.txt", &edge_file);

    let out_read = dir.run(
        &[
            "read",
            "--block-bytes",
            "4",
            "edge.txt:1-3",
            "edge.txt:4-5",
            "edge.txt:6-10",
        ],
        None,
    );
    assert_eq!(out_read.status.code(), Some(0), "stderr: {}", stderr_str(&out_read));
    let read_text = stdout_str(&out_read);
    let expected_158_trunc = format!("{}...", "z".repeat(157));
    assert_eq!(expected_158_trunc.chars().count(), 160);
    assert!(
        read_text.contains("=== edge.txt:1-3 (3 lines, 33 bytes, folded) ===\nfirst_non_empty = 1 ...\n"),
        "got:\n{read_text}"
    );
    assert!(
        read_text.contains(&format!(
            "=== edge.txt:4-5 (2 lines, 173 bytes, folded) ===\n{expected_158_trunc}\n"
        )),
        "got:\n{read_text}"
    );
    assert!(
        read_text.contains("=== edge.txt:6-10 (5 lines, 5 bytes, folded) ===\n...\n"),
        "got:\n{read_text}"
    );

    // 3. outline must NOT truncate long signatures (>160 chars)
    let long_params = (0..20)
        .map(|i| format!("param_{i:02}: int"))
        .collect::<Vec<_>>()
        .join(", ");
    let gd = format!("func very_long_sig({long_params}) -> void:\n\tpass\n");
    dir.write("long_sig.gd", &gd);
    let out_outline = dir.run(&["outline", "long_sig.gd"], None);
    assert_eq!(out_outline.status.code(), Some(0));
    let outline_text = stdout_str(&out_outline);
    assert!(
        outline_text.contains(&format!("func very_long_sig({long_params}) -> void")),
        "outline should not truncate signatures, got:\n{outline_text}"
    );
}

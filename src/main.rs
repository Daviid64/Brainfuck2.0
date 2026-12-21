use std::env;
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::process::{Command, exit};

const MAX_NESTED_LOOPS: usize = 1024;
const TAPE_SIZE: usize = 30000;
const MAX_REPEAT: usize = 1_000_000;

#[derive(Clone, Copy, Debug)]
enum OpKind {
    Add,
    Move,
    Out,
    In,
    Jz,
    Jnz,
    Clear,
    ScanR,
    ScanL,
    PrintStr,
    ReadStr,
    MulAdd,
    PrintNum,
    Goto,
}

#[derive(Clone, Copy, Debug)]
struct Op {
    kind: OpKind,
    arg: i32,
    arg2: i32,
}

struct Program {
    ops: Vec<Op>,
    numbers: Vec<String>,
}

impl Program {
    fn new() -> Self {
        Program { ops: Vec::new(), numbers: Vec::new() }
    }

    fn emit(&mut self, kind: OpKind, arg: i32) {
        self.ops.push(Op { kind, arg, arg2: 0 });
    }
}

/* ── Lecture du fichier ── */
fn read_file(path: &str) -> String {
    let mut file = File::open(path).unwrap_or_else(|e| {
        eprintln!("Erreur: impossible d'ouvrir {}: {}", path, e);
        exit(1);
    });
    let mut content = String::new();
    file.read_to_string(&mut content).unwrap_or_else(|e| {
        eprintln!("Erreur de lecture de {}: {}", path, e);
        exit(1);
    });
    content
}

/* ── Préfixes de répétition (12+) et affectation (72=) ── */
fn expand_repeats(src: &str) -> String {
    let chars: Vec<char> = src.chars().collect();
    let mut out = String::new();
    let mut i = 0;

    while i < chars.len() {
        if chars[i].is_ascii_digit() {
            // On lit tout le nombre (ex. "72")
            let mut n: usize = 0;
            while i < chars.len() && chars[i].is_ascii_digit() {
                n = n
                    .saturating_mul(10)
                    .saturating_add(chars[i].to_digit(10).unwrap() as usize);
                i += 1;
            }

            if i < chars.len() && chars[i] == '=' {
                // Affectation : 72= met la case courante à 72
                out.push_str("[-]");
                for _ in 0..(n % 256) {
                    out.push('+');
                }
                i += 1;
            } else if i < chars.len() && "+-<>.,$@".contains(chars[i]) {
                // Répétition : 12+ répète le + douze fois
                if n > MAX_REPEAT {
                    eprintln!("Erreur : répétition trop grande ({} > {})", n, MAX_REPEAT);
                    exit(1);
                }
                for _ in 0..n {
                    out.push(chars[i]);
                }
                i += 1;
            }
            // sinon : chiffres ignorés (commentaire)
        } else if chars[i] == '=' {
            // = tout seul : met la case à 0
            out.push_str("[-]");
            i += 1;
        } else if chars[i] == '#' {
            // ← VOTRE NOUVEAU BLOC ICI
            // #10 : on recopie le # et ses chiffres tels quels, sans les interpréter
            out.push('#');
            i += 1;
            while i < chars.len() && chars[i].is_ascii_digit() {
                out.push(chars[i]);
                i += 1;
            }

        } else if chars[i] == 'P' {
    // P -> 17 : aller directement à la case 17
    let mut j = i + 1;
    while j < chars.len() && chars[j] == ' ' { j += 1; }
    if j + 1 < chars.len() && chars[j] == '-' && chars[j + 1] == '>' {
        j += 2;
        while j < chars.len() && chars[j] == ' ' { j += 1; }
        let start = j;
        while j < chars.len() && chars[j].is_ascii_digit() { j += 1; }
        if j > start {
            let num: String = chars[start..j].iter().collect();
            out.push('^');
            out.push_str(&num);
            out.push(' ');            // sépare le nombre de ce qui suit
            i = j;
            continue;
        }
    }
    // Pas une vraie instruction : ce P est un commentaire
    i += 1;

        } else {
            out.push(chars[i]);
            i += 1;
        }
    }
    out
}

/* ── Vérification des crochets ── */
fn check_brackets(src: &str) {
    let mut depth = 0i64;
    for (i, c) in src.chars().enumerate() {
        match c {
            '[' => depth += 1,
            ']' => {
                depth -= 1;
                if depth < 0 {
                    eprintln!("Erreur : ']' sans '[' à la position {}", i);
                    exit(1);
                }
            }
            _ => {}
        }
    }
    if depth != 0 {
        eprintln!("Erreur : {} '[' non fermé(s)", depth);
        exit(1);
    }
}

/* ── Compilation vers IR optimisé ── */
fn compile_to_ir(src: &str) -> Program {
    let mut p = Program::new();
    let mut label = 0;
    let mut loop_stack = [0i32; MAX_NESTED_LOOPS];
    let mut depth = 0usize;
    let mut i = 0usize;
    let bytes = src.as_bytes();

    while i < bytes.len() {
        let c = bytes[i] as char;

        // Fusion des +/-
        if c == '+' || c == '-' {
            let mut delta = 0i32;
            while i < bytes.len() && (bytes[i] == b'+' || bytes[i] == b'-') {
                delta += if bytes[i] == b'+' { 1 } else { -1 };
                i += 1;
            }
            if delta != 0 {
                p.emit(OpKind::Add, delta);
            }
            continue;
        }

        // Fusion des </>
        if c == '>' || c == '<' {
            let mut delta = 0i32;
            while i < bytes.len() && (bytes[i] == b'>' || bytes[i] == b'<') {
                delta += if bytes[i] == b'>' { 1 } else { -1 };
                i += 1;
            }
            if delta != 0 {
                p.emit(OpKind::Move, delta);
            }
            continue;
        }

        match c {
            '.' => p.emit(OpKind::Out, 0),
            ',' => p.emit(OpKind::In, 0),
            '$' => p.emit(OpKind::PrintStr, 0),
            '#' => {
                // On lit tous les chiffres qui suivent le #
                let mut j = i + 1;
                while j < bytes.len() && bytes[j].is_ascii_digit() {
                    j += 1;
                }
                let digits = &src[i + 1..j];

                // Il faut des chiffres ET un '.' juste après
                if !digits.is_empty() && j < bytes.len() && bytes[j] == b'.' {
                    let trimmed = digits.trim_start_matches('0');
                    let text = if trimmed.is_empty() { "0" } else { trimmed };
                    let idx = p.numbers.len();
                    p.numbers.push(text.to_string());
                    p.emit(OpKind::PrintNum, idx as i32);
                    j += 1;                      // on consomme le '.'
                }
                i = j;
                continue;
            }
            '@' => p.emit(OpKind::ReadStr, 0),
            '[' => {
                // Optimisations spéciales de motifs
                if i + 2 < bytes.len() {
                    if (bytes[i + 1] == b'-' || bytes[i + 1] == b'+') && bytes[i + 2] == b']' {
                        p.emit(OpKind::Clear, 0);
                        i += 3;
                        continue;
                    }
                    if bytes[i + 1] == b'>' && bytes[i + 2] == b']' {
                        p.emit(OpKind::ScanR, 0);
                        i += 3;
                        continue;
                    }
                    if bytes[i + 1] == b'<' && bytes[i + 2] == b']' {
                        p.emit(OpKind::ScanL, 0);
                        i += 3;
                        continue;
                    }
                }

                if depth >= MAX_NESTED_LOOPS {
                    eprintln!("Erreur : trop de boucles imbriquées (max {})", MAX_NESTED_LOOPS);
                    exit(1);
                }
                loop_stack[depth] = label;
                depth += 1;
                p.emit(OpKind::Jz, label);
                label += 1;
            }
            ']' => {
                if depth == 0 {
                    eprintln!("Erreur : ']' sans '['");
                    exit(1);
                }
                depth -= 1;
                let id = loop_stack[depth];
                p.emit(OpKind::Jnz, id);
            }

            '^' => {
                let mut j = i + 1;
                let mut n: usize = 0;
                let mut has_digits = false;
                while j < bytes.len() && bytes[j].is_ascii_digit() {
                    n = n.saturating_mul(10).saturating_add((bytes[j] - b'0') as usize);
                    has_digits = true;
                    j += 1;
                }
                if has_digits {
                    p.emit(OpKind::Goto, (n % TAPE_SIZE) as i32);
                }
                i = j;
                continue;
            }

            _ => {} // commentaire, tout caractère non-BF est ignoré
        }
        i += 1;
    }

    p
}

/* ── Optimisation des boucles de type [->+<] ── */
fn optimize_loops(ops: &[Op]) -> Vec<Op> {
    let mut out: Vec<Op> = Vec::new();
    let mut i = 0;
    while i < ops.len() {
        if let OpKind::Jz = ops[i].kind {
            // 1. On cherche la fin de la boucle, en n'acceptant que Add et Move
            let mut j = i + 1;
            let mut simple = true;
            while j < ops.len() && !matches!(ops[j].kind, OpKind::Jnz) {
                if !matches!(ops[j].kind, OpKind::Add | OpKind::Move) {
                    simple = false;
                    break;
                }
                j += 1;
            }

            if simple && j < ops.len() {
                // 2. On "simule" un tour de boucle
                let mut off = 0i32;
                let mut deltas: Vec<(i32, i32)> = Vec::new(); // (case, changement)
                for op in &ops[i + 1..j] {
                    match op.kind {
                        OpKind::Move => off += op.arg,
                        OpKind::Add => match deltas.iter_mut().find(|(o, _)| *o == off) {
                            Some(e) => e.1 += op.arg,
                            None => deltas.push((off, op.arg)),
                        },
                        _ => {}
                    }
                }

                // 3. On vérifie les conditions
                let origin = deltas.iter().find(|(o, _)| *o == 0).map(|e| e.1);
                if off == 0 && origin == Some(-1) {
                    for (o, d) in deltas {
                        if o != 0 {
                            out.push(Op { kind: OpKind::MulAdd, arg: o, arg2: d });
                        }
                    }
                    out.push(Op { kind: OpKind::Clear, arg: 0, arg2: 0 });
                    i = j + 1;   // on saute toute la boucle d'origine
                    continue;
                }
            }
        }
        out.push(ops[i]);
        i += 1;
    }
    out
}

/* ── Génération du code Rust ──
   Jz/Jnz sont toujours parfaitement imbriqués (garanti par check_brackets
   + la pile loop_stack), donc on peut les traduire directement en
   `while tape[ptr] != 0 { ... }` sans avoir besoin de goto/labels. */

fn gen_rust(p: &Program, mut out: impl Write) -> io::Result<()> {
    let moves_ptr = p.ops.iter().any(|op| {
        matches!(op.kind, OpKind::Move | OpKind::ScanR | OpKind::ScanL | OpKind::Goto)
    });
    let uses_input = p.ops.iter().any(|op| {
        matches!(op.kind, OpKind::In | OpKind::ReadStr)
    });

    writeln!(out, "// Fichier généré automatiquement par bfc-rs. Ne pas éditer à la main.")?;
    if uses_input {
        writeln!(out, "use std::io::{{self, BufRead, Read, Write}};")?;
    } else {
        writeln!(out, "use std::io::{{self, Write}};")?;
    }
    writeln!(out)?;
    writeln!(out, "fn main() {{")?;
    writeln!(out, "    let mut tape: [u8; {}] = [0; {}];", TAPE_SIZE, TAPE_SIZE)?;
    if moves_ptr {
        writeln!(out, "    let mut ptr: usize = 0;")?;
    } else {
        writeln!(out, "    let ptr: usize = 0;")?;
    }
    if uses_input {
        writeln!(out, "    let stdin = io::stdin();")?;
        writeln!(out, "    let mut stdin_lock = stdin.lock();")?;
    }
    writeln!(out, "    let stdout = io::stdout();")?;
    writeln!(out, "    let mut out = io::BufWriter::new(stdout.lock());")?;
    writeln!(out)?;

    for op in &p.ops {
        match op.kind {
            OpKind::Add => {
                // wrapping_add : arithmétique modulo 256, comme unsigned char en C
                if op.arg == 1 {
                    writeln!(out, "    tape[ptr] = tape[ptr].wrapping_add(1);")?;
                } else if op.arg == -1 {
                    writeln!(out, "    tape[ptr] = tape[ptr].wrapping_sub(1);")?;
                } else if op.arg > 0 {
                    writeln!(out, "    tape[ptr] = tape[ptr].wrapping_add({});", op.arg)?;
                } else {
                    writeln!(out, "    tape[ptr] = tape[ptr].wrapping_sub({});", -op.arg)?;
                }
            }
            OpKind::Move => {
                // wrapping pour rester cohérent avec le comportement "tore" classique de BF
                if op.arg > 0 {
                    writeln!(out, "    ptr = (ptr + {}) % {};", op.arg, TAPE_SIZE)?;
                } else {
                    writeln!(
                        out,
                        "    ptr = (ptr + {} - {}) % {};",
                        TAPE_SIZE, -op.arg, TAPE_SIZE
                    )?;
                }
            }
            OpKind::Out => {
                writeln!(out, "    out.write_all(&[tape[ptr]]).unwrap();")?;
            }
            OpKind::In => {
                writeln!(out, "    {{")?;
                writeln!(out, "        let mut buf = [0u8; 1];")?;
                writeln!(out, "        out.flush().unwrap();")?;
                writeln!(
                    out,
                    "        tape[ptr] = if stdin_lock.read(&mut buf).unwrap_or(0) > 0 {{ buf[0] }} else {{ 0 }};"
                )?;
                writeln!(out, "    }}")?;
            }
            OpKind::Jz => {
                writeln!(out, "    while tape[ptr] != 0 {{")?;
            }
            OpKind::Jnz => {
                writeln!(out, "    }}")?;
            }
            OpKind::Clear => {
                writeln!(out, "    tape[ptr] = 0;")?;
            }
            OpKind::ScanR => {
                writeln!(out, "    while tape[ptr] != 0 {{ ptr = (ptr + 1) % {}; }}", TAPE_SIZE)?;
            }
            OpKind::ScanL => {
                writeln!(
                    out,
                    "    while tape[ptr] != 0 {{ ptr = (ptr + {} - 1) % {}; }}",
                    TAPE_SIZE, TAPE_SIZE
                )?;
            }
            OpKind::PrintStr => {
                writeln!(out, "    {{")?;
                writeln!(out, "        let mut p = ptr;")?;
                writeln!(out, "        while tape[p] != 0 {{")?;
                writeln!(out, "            out.write_all(&[tape[p]]).unwrap();")?;
                writeln!(out, "            p = (p + 1) % {};", TAPE_SIZE)?;
                writeln!(out, "        }}")?;
                writeln!(out, "    }}")?;
            }
            OpKind::ReadStr => {
                writeln!(out, "    {{")?;
                writeln!(out, "        out.flush().unwrap();")?;
                writeln!(out, "        let mut line: Vec<u8> = Vec::new();")?;
                writeln!(out, "        stdin_lock.read_until(b'\\n', &mut line).unwrap_or(0);")?;
                writeln!(out, "        while matches!(line.last(), Some(b'\\n') | Some(b'\\r')) {{ line.pop(); }}")?;
                writeln!(out, "        let mut p = ptr;")?;
                writeln!(out, "        for b in line {{")?;
                writeln!(out, "            tape[p] = b;")?;
                writeln!(out, "            p = (p + 1) % {};", TAPE_SIZE)?;
                writeln!(out, "        }}")?;
                writeln!(out, "        tape[p] = 0;")?;
                writeln!(out, "    }}")?;
            }

            OpKind::MulAdd => {
                let k = op.arg2.rem_euclid(256);
                let idx = if op.arg >= 0 {
                    format!("(ptr + {}) % {}", op.arg, TAPE_SIZE)
                } else {
                    format!("(ptr + {} - {}) % {}", TAPE_SIZE, -op.arg, TAPE_SIZE)
                };
                writeln!(
                    out,
                    "    {{ let v = tape[ptr]; let t = {}; tape[t] = tape[t].wrapping_add(v.wrapping_mul({})); }}",
                    idx, k
                )?;
            }

            OpKind::PrintNum => {
                let text = &p.numbers[op.arg as usize];
                writeln!(out, "    out.write_all(b\"{}\").unwrap();", text)?;
            }

            OpKind::Goto => {
                writeln!(out, "    ptr = {};", op.arg)?;
            }   

        }
    }

    writeln!(out, "    out.flush().unwrap();")?;
    writeln!(out, "}}")?;
    Ok(())
}

/* ── Statistiques ── */
fn print_stats(src: &str, p: &Program) {
    let raw: usize = src.chars().filter(|&c| "+-<>[].,$@".contains(c)).count();
    let ir = p.ops.len();
    println!("instructions brutes : {}", raw);
    println!("instructions IR     : {}", ir);
    if raw > 0 {
        println!(
            "taux de réduction  : {:.1}%",
            100.0 * (raw as i64 - ir as i64) as f64 / raw as f64
        );
    }
}

fn main() {
    let args: Vec<String> = env::args().collect();
    let mut src_path = None;
    let mut out_name = "a.out".to_string();
    let mut keep_rs = false;
    let mut stats = false;
    let mut emit_rs_only = false;

    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "-o" if i + 1 < args.len() => {
                out_name = args[i + 1].clone();
                i += 1;
            }
            "--keep-rs" => keep_rs = true,
            "--stats" => stats = true,
            "--emit-rs" => emit_rs_only = true,
            "--help" => {
                println!("usage: bfc <source.bf> [-o output] [--keep-rs] [--stats] [--emit-rs]");
                println!("Options:");
                println!("  -o <output>     nom du binaire de sortie (défaut: a.out)");
                println!("  --keep-rs       conserver le fichier .rs intermédiaire");
                println!("  --stats         afficher les statistiques d'optimisation");
                println!("  --emit-rs       générer uniquement le code Rust");
                return;
            }
            arg if !arg.starts_with('-') => src_path = Some(arg.to_string()),
            arg => {
                eprintln!("Option inconnue : {}", arg);
                exit(1);
            }
        }
        i += 1;
    }

    let src_path = src_path.unwrap_or_else(|| {
        eprintln!("usage: bfc <source.bf> [-o output] [--help]");
        exit(1);
    });

    let src = expand_repeats(&read_file(&src_path));
    check_brackets(&src);

    let mut prog = compile_to_ir(&src);
    prog.ops = optimize_loops(&prog.ops);

    if stats {
        print_stats(&src, &prog);
    }

    let rs_path = if emit_rs_only {
        let mut path = src_path.clone();
        if let Some(dot) = path.rfind('.') {
            path.replace_range(dot.., ".rs");
        } else {
            path.push_str(".rs");
        }
        path
    } else {
        format!("/tmp/bfc_{}.rs", std::process::id())
    };

    {
        let file = File::create(&rs_path).unwrap_or_else(|e| {
            eprintln!("Impossible de créer {}: {}", rs_path, e);
            exit(1);
        });
        gen_rust(&prog, file).expect("Échec de l'écriture du code Rust");
    }

    if emit_rs_only {
        println!("Code Rust généré : {}", rs_path);
    } else {
        // Compilation avec rustc
        let status = Command::new("rustc")
            .args(["-O", "-o", &out_name, &rs_path])
            .status()
            .expect("Impossible d'exécuter rustc (est-il installé et dans le PATH ?)");

        if keep_rs {
            let mut dst = src_path.clone();
            if let Some(dot) = dst.rfind('.') {
                dst.replace_range(dot.., ".rs");
            } else {
                dst.push_str(".rs");
            }
            fs::rename(&rs_path, &dst).ok();
            eprintln!("Code Rust conservé : {}", dst);
        } else {
            let _ = fs::remove_file(&rs_path);
        }

        if !status.success() {
            eprintln!("Erreur : rustc a échoué");
            exit(1);
        }

        eprintln!("Compilé → {}", out_name);
    }
}

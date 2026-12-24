use std::env;
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::process::{Command, exit};
use std::collections::HashMap;

const MAX_NESTED_LOOPS: usize = 1024;
const TAPE_SIZE: usize = 30000;
const MAX_REPEAT: usize = 1_000_000;

/// Une variable : la case de son premier octet (le poids faible) et sa largeur en octets (1, 2 ou 4).
/// Un nombre de plusieurs octets occupe des cases consécutives, poids faible d'abord.
#[derive(Debug, Clone, Copy, PartialEq)]
struct VarRef {
    addr: usize,
    w: u8,
}

impl VarRef {
    /// Écriture dans le texte interne : adresse puis largeur, par exemple "12x2"
    fn enc(&self) -> String {
        format!("{}x{}", self.addr, self.w)
    }
    fn dec(s: &str) -> VarRef {
        let (a, w) = s.split_once('x').unwrap();
        VarRef { addr: a.parse().unwrap(), w: w.parse().unwrap() }
    }
}

/// Une adresse mémoire : le contenu d'une variable (calculé à l'exécution), ou un nombre fixe
#[derive(Debug, Clone, Copy, PartialEq)]
enum Addr {
    Var(VarRef),
    Const(u32),
    MachineVar(VarRef), // M[adr] : une vraie adresse de la machine (avec --os), et non une case de la bande
    MachineConst(u32),
}

impl Addr {
    fn is_machine(&self) -> bool {
        matches!(self, Addr::MachineVar(_) | Addr::MachineConst(_))
    }
}

/// Un accès à la mémoire par adresse
/// kind : 'L' lecture  [adr] -> x    'S' écriture  x -> [adr]    'N' écriture d'un nombre  5 -> [adr]
#[derive(Clone, Copy, Debug)]
struct MemOp {
    kind: char,
    addr: Addr,
    var: VarRef, // la variable lue ou écrite (inutilisée pour 'N')
    value: u32,  // le nombre écrit (pour 'N')
}

/// Une variable de texte : sa première case et le nombre maximum d'octets du texte.
/// Elle occupe cap + 1 cases : le texte, puis un 0 qui marque la fin.
#[derive(Debug, Clone, Copy, PartialEq)]
struct StrRef {
    addr: usize,
    cap: usize,
}

/// Un morceau de texte : connu à la compilation, ou contenu dans une variable de texte
#[derive(Debug, Clone, PartialEq)]
enum Part {
    Lit(String),
    Var(StrRef),
}

/// Une opération sur les textes
#[derive(Debug, Clone, PartialEq)]
enum TextOp {
    Set(Vec<Part>, StrRef),    // "Bob" -> nom   a + b -> nom  (morceaux mis bout à bout, destination)
    Print(StrRef),             // $nom.
    Read(StrRef),              // @nom
    If(StrRef, char, Part),    // si nom == "Bob"
    While(StrRef, char, Part), // tantque nom != "fin"
}

enum Name {
    Const(i64),   // constante : une valeur connue à la compilation
    Text(String), // constante de texte
    Str(StrRef),  // variable de texte
    Var(VarRef),  // variable : sa case et sa largeur
    Func(usize),  // fonction : son numéro
}
type Consts = HashMap<String, (Name, usize)>; // nom → (sens, ligne de définition)

/// Deuxième opérande d'un calcul : une variable (lue à l'exécution) ou un nombre connu
#[derive(Debug, Clone, Copy, PartialEq)]
enum Rhs {
    Cell(VarRef), // une variable
    Num(u32),     // un nombre (ou une constante, ou un calcul) connu à la compilation
}

/// Une condition : src <comparaison> rhs
/// cmp : 'e' ==   'n' !=   'l' <   'g' >   'L' <=   'G' >=
#[derive(Clone, Copy, Debug)]
struct Cond {
    src: VarRef,
    cmp: char,
    rhs: Rhs,
}

/// Un calcul : dst = src <op> rhs
#[derive(Clone, Copy, Debug)]
struct Calc {
    src: VarRef,
    op: char, // + - * / % & | ^ et '<' ('<<') '>' ('>>')
    rhs: Rhs,
    dst: VarRef,
}

#[derive(Debug, Clone, PartialEq)]
enum Tok {
    Instr(char),         // + - < > [ ] . , $ @
    Repeat(usize, char), // 12+  (répétition)
    Set(usize),          // 72=  (affectation)
    Clear,               // =    (mettre la case à 0)
    Print(String),       // #50. (afficher un nombre ou un texte connu à la compilation)
    Goto(usize),         // P -> 17
    PrintCell(Option<VarRef>), // #age. (Some(variable)) ou #. (None = case courante)
    Copy(VarRef, VarRef),  // age -> copie  (source, destination)
    Assign(u32, VarRef),   // 1000 -> total  (valeur, destination)
    Push(VarRef),          // x -> pile
    PushNum(u32),          // 5 -> pile
    Pop(VarRef),           // pile -> x
    Load(Addr, VarRef),    // [adr] -> x     (adresse, variable qui reçoit)
    Store(VarRef, Addr),   // x -> [adr]     (variable, adresse)
    StoreNum(u32, Addr),   // 65 -> [adr]    (valeur, adresse)
    Calc(VarRef, char, Rhs, VarRef), // a + b -> total  (source, opération, opérande, destination)
    If(VarRef, char, Rhs), // si a < b   (variable, comparaison, opérande)
    While(VarRef, char, Rhs), // tantque a < b   (variable, comparaison, opérande)
    Text(TextOp),         // opération sur les textes
    Else,                 // sinon
    CallSelf(usize, usize, usize, usize), // fact(n - 1) dans fact : (fonction, paramètres, nouvelles valeurs, taille)
    ElseIf,               // sinonsi (suivi de sa condition, un jeton If)
    End,                  // fin
    FnStart(usize),       // F: nom   (début de la définition de la fonction n°)
    FnEnd,                // :F       (fin de la définition)
    Call(usize),          // carre    (appel de la fonction n°)
}

struct Token {
    tok: Tok,
    line: usize,         // numéro de ligne, pour les messages d'erreur
}

const REPEATABLE: &str = "+-<>.,$@";
const BF_CHARS: &str = "+-<>[].,$@";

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
    PrintCell,
    Copy,
    Calc,
    SetVar,
    Mem,
    Text,
    If,
    While,
    Else,
    EndIf,
    FnStart,
    FnEnd,
    Call,
}

#[derive(Clone, Copy, Debug)]
struct Op {
    kind: OpKind,
    arg: i32,
    arg2: i32,
    arg3: i32,
}

struct Program {
    ops: Vec<Op>,
    numbers: Vec<String>,
    calcs: Vec<Calc>,
    conds: Vec<Cond>,
    mems: Vec<MemOp>,
    texts: Vec<TextOp>,
    self_calls: Vec<(usize, usize, usize)>, // appels récursifs : (paramètres, nouvelles valeurs, taille)
    os: bool, // vrai avec --os : programme qui démarre sans système
}

impl Program {
    fn new() -> Self {
        Program { ops: Vec::new(), numbers: Vec::new(), calcs: Vec::new(), conds: Vec::new(), mems: Vec::new(), texts: Vec::new(), self_calls: Vec::new(), os: false }
    }

    fn emit(&mut self, kind: OpKind, arg: i32) {
        self.ops.push(Op { kind, arg, arg2: 0, arg3: 0 });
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

fn parse_num(digits: &[char]) -> usize {
    let mut n: usize = 0;
    for d in digits {
        n = n.saturating_mul(10).saturating_add(d.to_digit(10).unwrap() as usize);
    }
    n
}

/// Les mots du langage, qui ne peuvent pas servir de noms
const RESERVED: [&str; 14] =
    ["C", "P", "V", "V8", "V16", "V32", "T", "F", "si", "sinon", "sinonsi", "tantque", "fin", "pile"];

fn lex_error(line: usize, msg: &str) -> ! {
    eprintln!("Erreur ligne {} : {}", line, msg);
    exit(1);
}

fn escape_value(c: char, line: usize) -> u32 {
    match c {
        'n' => 10,
        't' => 9,
        'r' => 13,
        '0' => 0,
        '\\' => 92,
        '\'' => 39,
        '"' => 34,
        _ => lex_error(line, &format!("séquence d'échappement inconnue : \\{}", c)),
    }
}

/// Lit un nombre à la position i : des chiffres (72), de l'hexadécimal (0xB8000) ou un caractère ('A').
fn read_number(chars: &[char], i: &mut usize, line: usize) -> usize {
    if chars[*i] == '0' && *i + 2 < chars.len() && (chars[*i + 1] == 'x' || chars[*i + 1] == 'X') && chars[*i + 2].is_ascii_hexdigit() {
        let mut n: usize = 0;
        *i += 2;
        while *i < chars.len() && chars[*i].is_ascii_hexdigit() {
            n = n.saturating_mul(16).saturating_add(chars[*i].to_digit(16).unwrap() as usize);
            *i += 1;
        }
        if *i < chars.len() && (chars[*i].is_alphanumeric() || chars[*i] == '_') {
            lex_error(line, &format!("'{}' n'est pas un chiffre hexadécimal (0 à 9 et A à F)", chars[*i]));
        }
        return n;
    }
    if chars[*i].is_ascii_digit() {
        let start = *i;
        while *i < chars.len() && chars[*i].is_ascii_digit() {
            *i += 1;
        }
        return parse_num(&chars[start..*i]);
    }

    // Sinon : un caractère entre apostrophes, 'A' ou '\n'
    let mut j = *i + 1;
    if j >= chars.len() || chars[j] == '\n' {
        lex_error(line, "caractère non fermé")
    }
    let value: u32 = if chars[j] == '\\' {
        j += 1;
        if j >= chars.len() {
            lex_error(line, "séquence d'échappement incomplète")
        }
        let v = escape_value(chars[j], line);
        j += 1;
        v
    } else if chars[j] == '\'' {
        lex_error(line, "caractère vide ''")
    } else {
        let v = chars[j] as u32;
        j += 1;
        v
    };
    if j >= chars.len() || chars[j] != '\'' {
        lex_error(line, "caractère non fermé (il manque l'apostrophe finale)")
    }
    if value > 127 {
        lex_error(line, "seuls les caractères ASCII sont acceptés entre apostrophes")
    }
    *i = j + 1;
    value as usize
}

fn skip_spaces(chars: &[char], i: &mut usize) {
    while *i < chars.len() && (chars[*i] == ' ' || chars[*i] == '\t') {
        *i += 1;
    }
}

/// facteur : un nombre, un caractère 'A', une constante, ou (expression)
fn parse_factor(chars: &[char], i: &mut usize, line: usize, consts: &Consts) -> i64 {
    if *i >= chars.len() {
        lex_error(line, "nombre attendu");
    }
    if chars[*i] == '(' {
        *i += 1;
        let v = parse_sum(chars, i, line, consts);
        skip_spaces(chars, i);
        if *i >= chars.len() || chars[*i] != ')' {
            lex_error(line, "parenthèse fermante ')' manquante");
        }
        *i += 1;
        return v;
    }
    if chars[*i].is_ascii_digit() || chars[*i] == '\'' {
        let n = read_number(chars, i, line);
        return i64::try_from(n).unwrap_or(i64::MAX);
    }
    if chars[*i].is_alphabetic() || chars[*i] == '_' {
        let start = *i;
        while *i < chars.len() && (chars[*i].is_alphanumeric() || chars[*i] == '_') {
            *i += 1;
        }
        let name: String = chars[start..*i].iter().collect();
        return match consts.get(&name) {
            Some((Name::Const(v), _)) => *v,
            Some((Name::Var(_), _)) => lex_error(
                line,
                &format!(
                    "'{}' est une variable : utilisez 'P -> {}' pour vous placer dessus",
                    name, name
                ),
            ),
            Some((Name::Func(_), _)) => lex_error(
                line,
                &format!("'{}' est une fonction : elle s'appelle par son nom, elle n'a pas de valeur", name),
            ),
            Some((Name::Text(_), _)) | Some((Name::Str(_), _)) => {
                lex_error(line, &format!("'{}' est un texte : il faut un nombre ici", name))
            }
            None => lex_error(line, &format!("constante inconnue : '{}'", name)),
        };
    }
    if chars[*i] == '"' {
        lex_error(line, "il faut un nombre ici, pas un texte entre guillemets");
    }
    lex_error(line, "nombre attendu")
}

/// terme : facteur (* / % facteur)*
fn parse_term(chars: &[char], i: &mut usize, line: usize, nested: bool, consts: &Consts) -> i64 {
    if nested {
        skip_spaces(chars, i);
    }
    let mut value = parse_factor(chars, i, line, consts);
    loop {
        if nested {
            skip_spaces(chars, i);
        }
        if *i >= chars.len() {
            break;
        }
        let op = chars[*i];
        if op != '*' && op != '/' && op != '%' {
            break;
        }
        // "//" est un commentaire, pas une division
        if op == '/' && *i + 1 < chars.len() && chars[*i + 1] == '/' {
            break;
        }
        *i += 1;
        if nested {
            skip_spaces(chars, i);
        }
        let rhs = parse_factor(chars, i, line, consts);
        let r = match op {
            '*' => value.checked_mul(rhs),
            '/' => {
                if rhs == 0 {
                    lex_error(line, "division par zéro")
                } else {
                    value.checked_div(rhs)
                }
            }
            _ => {
                if rhs == 0 {
                    lex_error(line, "modulo par zéro")
                } else {
                    value.checked_rem(rhs)
                }
            }
        };
        value = r.unwrap_or_else(|| lex_error(line, "dépassement de capacité dans le calcul"));
    }
    value
}

/// somme : terme (+ - terme)*   (uniquement entre parenthèses)
fn parse_sum(chars: &[char], i: &mut usize, line: usize, consts: &Consts) -> i64 {
    let mut value = parse_term(chars, i, line, true, consts);
    loop {
        skip_spaces(chars, i);
        if *i >= chars.len() {
            break;
        }
        let op = chars[*i];
        if op != '+' && op != '-' {
            break;
        }
        *i += 1;
        let rhs = parse_term(chars, i, line, true, consts);
        let r = if op == '+' {
            value.checked_add(rhs)
        } else {
            value.checked_sub(rhs)
        };
        value = r.unwrap_or_else(|| lex_error(line, "dépassement de capacité dans le calcul"));
    }
    value
}

/// Deuxième opérande d'un calcul ou d'une condition
enum Operand {
    Cell(VarRef), // une variable
    Value(i64),  // un nombre, une constante, un caractère ou un calcul
}

fn read_operand(chars: &[char], j: &mut usize, line: usize, consts: &Consts) -> Operand {
    if *j < chars.len() && (chars[*j].is_alphabetic() || chars[*j] == '_') {
        let mut k = *j;
        while k < chars.len() && (chars[k].is_alphanumeric() || chars[k] == '_') {
            k += 1;
        }
        let name: String = chars[*j..k].iter().collect();
        if let Some((Name::Var(a), _)) = consts.get(&name) {
            *j = k;
            return Operand::Cell(*a);
        }
    }
    Operand::Value(parse_term(chars, j, line, false, consts))
}

/// Lit un nom à la position j (sans avancer) : renvoie le nom et la position juste après
fn peek_name(chars: &[char], j: usize) -> Option<(String, usize)> {
    if j >= chars.len() || !(chars[j].is_alphabetic() || chars[j] == '_') {
        return None;
    }
    let mut k = j;
    while k < chars.len() && (chars[k].is_alphanumeric() || chars[k] == '_') {
        k += 1;
    }
    Some((chars[j..k].iter().collect(), k))
}

/// Lit un texte entre guillemets (j pointe sur le premier) et place j après le dernier
fn read_string(chars: &[char], j: &mut usize, line: usize) -> String {
    let mut text = String::new();
    *j += 1;
    loop {
        if *j >= chars.len() || chars[*j] == '\n' {
            lex_error(line, "chaîne non fermée (il manque le guillemet final)");
        }
        let ch = chars[*j];
        if ch == '"' {
            break;
        }
        if ch == '\\' {
            *j += 1;
            if *j >= chars.len() {
                lex_error(line, "séquence d'échappement incomplète");
            }
            text.push((escape_value(chars[*j], line) as u8) as char);
        } else {
            text.push(ch);
        }
        *j += 1;
    }
    *j += 1; // on passe le guillemet fermant
    text
}

/// Lit un morceau de texte : "Bonjour", une constante de texte ou une variable de texte.
/// Renvoie None (sans avancer) si ce n'est pas un texte.
fn read_text_part(chars: &[char], j: &mut usize, line: usize, consts: &Consts) -> Option<Part> {
    if *j < chars.len() && chars[*j] == '"' {
        return Some(Part::Lit(read_string(chars, j, line)));
    }
    let (name, end) = peek_name(chars, *j)?;
    let part = match consts.get(&name) {
        Some((Name::Text(t), _)) => Part::Lit(t.clone()),
        Some((Name::Str(v), _)) => Part::Var(*v),
        _ => return None,
    };
    *j = end;
    Some(part)
}

/// Valeur d'une déclaration de texte : "deux mots", une constante de texte, ou un seul mot sans guillemets.
/// Renvoie None (sans avancer) si la valeur n'est pas un texte.
fn read_text_value(chars: &[char], j: &mut usize, line: usize, consts: &Consts) -> Option<String> {
    if *j < chars.len() && chars[*j] == '"' {
        return Some(read_string(chars, j, line));
    }
    let (name, end) = peek_name(chars, *j)?;
    match consts.get(&name) {
        Some((Name::Text(t), _)) => {
            *j = end;
            return Some(t.clone());
        }
        Some(_) => return None,
        None => {}
    }
    // un mot inconnu : c'est un texte, sauf s'il est au milieu d'un calcul (k * 2)
    let mut k = end;
    skip_spaces(chars, &mut k);
    let comment = k + 1 < chars.len() && chars[k] == '/' && chars[k + 1] == '/';
    if k < chars.len() && "*/%+-".contains(chars[k]) && !comment {
        return None;
    }
    // un deuxième mot derrière : il faut des guillemets (sauf si c'est une autre déclaration)
    if let Some((next, next_end)) = peek_name(chars, k) {
        if !(next_end < chars.len() && chars[next_end] == ':') {
            lex_error(line, &format!("un texte de plusieurs mots s'écrit entre guillemets : \"{} {}\"", name, next));
        }
    }
    *j = end;
    Some(name)
}

/// Suite d'un texte : + autre + autre ... -> nom -> copie      (j pointe juste après le premier morceau)
/// Renvoie faux (sans rien faire) s'il n'y a ni '+' suivi d'un texte, ni flèche.
fn read_text_arrows(tokens: &mut Vec<Token>, chars: &[char], j: &mut usize, line: usize, consts: &Consts, first: Part) -> bool {
    let mut parts = vec![first];
    let mut k = *j;
    loop {
        let mut m = k;
        skip_spaces(chars, &mut m);
        if m >= chars.len() || chars[m] != '+' {
            break;
        }
        m += 1;
        skip_spaces(chars, &mut m);
        match read_text_part(chars, &mut m, line, consts) {
            Some(part) => parts.push(part),
            None => {
                if let Some((name, _)) = peek_name(chars, m) {
                    let quoi = if consts.contains_key(&name) { "n'est pas un texte" } else { "est inconnu" };
                    lex_error(line, &format!("'{}' {} : on ne peut coller ensemble que des textes", name, quoi));
                }
                return false;
            }
        }
        k = m;
    }
    let mut arrow = match arrow_ahead(chars, k) {
        Some(a) => a,
        None => {
            if parts.len() > 1 {
                lex_error(line, "'->' attendu : écrivez par exemple 'prenom + nom -> phrase'");
            }
            return false;
        }
    };
    loop {
        let mut m = arrow + 2;
        skip_spaces(chars, &mut m);
        let (name, end) = match peek_name(chars, m) {
            Some(x) => x,
            None => lex_error(line, "nom d'une variable de texte attendu après '->'"),
        };
        let dst = match consts.get(&name) {
            Some((Name::Str(v), _)) => *v,
            Some((Name::Text(_), _)) => {
                lex_error(line, &format!("'{}' est une constante : on ne peut écrire que dans une variable", name))
            }
            Some(_) => lex_error(
                line,
                &format!("'{}' n'est pas une variable de texte : un texte se range dans une variable déclarée avec T:", name),
            ),
            None if name == "pile" => lex_error(line, "la pile contient des nombres, pas des textes"),
            None => lex_error(
                line,
                &format!("variable inconnue : '{}' (déclarez-la avec T20: {} = \"\")", name, name),
            ),
        };
        check_text_fits(&parts, dst, &name, line);
        tokens.push(Token { tok: Tok::Text(TextOp::Set(parts, dst)), line });
        parts = vec![Part::Var(dst)];
        k = end;
        match arrow_ahead(chars, k) {
            Some(a) => arrow = a,
            None => break,
        }
    }
    *j = k;
    true
}

/// Les morceaux connus à la compilation doivent tenir dans la variable
fn check_text_fits(parts: &[Part], dst: StrRef, name: &str, line: usize) {
    let known: usize = parts.iter().map(|p| if let Part::Lit(t) = p { t.len() } else { 0 }).sum();
    if known > dst.cap {
        lex_error(
            line,
            &format!(
                "texte trop long pour '{}' : {} cases nécessaires, {} réservées (une lettre accentuée prend 2 cases)",
                name, known, dst.cap
            ),
        );
    }
}

/// Condition sur des textes : nom == "Bob"   nom != autre   (et < > <= >= pour l'ordre alphabétique)
/// Renvoie None si la condition ne commence pas par un texte.
fn read_text_condition(chars: &[char], j: &mut usize, line: usize, consts: &Consts, keyword: &str) -> Option<(StrRef, char, Part)> {
    let mut k = *j;
    skip_spaces(chars, &mut k);
    let src = match read_text_part(chars, &mut k, line, consts)? {
        Part::Var(v) => v,
        Part::Lit(_) => lex_error(line, &format!("après '{}', écrivez d'abord une variable (exemple : {} nom == \"Bob\")", keyword, keyword)),
    };
    let cmp = read_comparison(chars, &mut k, line);
    skip_spaces(chars, &mut k);
    let rhs = match read_text_part(chars, &mut k, line, consts) {
        Some(part) => part,
        None => lex_error(line, "un texte se compare à un autre texte : \"Bob\", une constante ou une variable de texte"),
    };
    *j = k;
    Some((src, cmp, rhs))
}

/// Un paramètre de fonction : son nom et la variable qui le contient
#[derive(Clone, Debug)]
struct Param {
    name: String,
    var: ParamVar,
}

#[derive(Clone, Copy, Debug)]
enum ParamVar {
    Num(VarRef),
    Text(StrRef),
}

impl ParamVar {
    /// La même variable, décalée de n cases
    fn shift(self, n: usize) -> ParamVar {
        match self {
            ParamVar::Num(v) => ParamVar::Num(VarRef { addr: v.addr + n, w: v.w }),
            ParamVar::Text(v) => ParamVar::Text(StrRef { addr: v.addr + n, cap: v.cap }),
        }
    }
}

/// Une fonction du langage : ses paramètres, rangés côte à côte à partir de la case start (len cases)
struct FnInfo {
    params: Vec<Param>,
    start: usize,
    len: usize,
    // Quand la fonction s'appelle elle-même, les nouvelles valeurs sont d'abord calculées ici,
    // car elles peuvent dépendre des anciennes : fact(n - 1)
    tmp: Option<usize>,
}

/// Lit les paramètres d'une définition : (ligne, V16: total, T40: texte)     (i pointe sur la parenthèse)
fn read_params(chars: &[char], i: &mut usize, line: usize, next_var: &mut usize) -> Vec<Param> {
    let mut params: Vec<Param> = Vec::new();
    *i += 1;
    skip_spaces(chars, i);
    if *i < chars.len() && chars[*i] == ')' {
        *i += 1;
        return params;
    }
    loop {
        skip_spaces(chars, i);
        let (mut name, mut end) = match peek_name(chars, *i) {
            Some(x) => x,
            None => lex_error(line, "nom de paramètre attendu, par exemple F: ecrit(ligne, colonne, T40: texte)"),
        };
        // largeur : V: V8: V16: V32: ou T40:   (sans rien : V:)
        let mut kind = "V".to_string();
        if end < chars.len() && chars[end] == ':' {
            kind = name;
            *i = end + 1;
            skip_spaces(chars, i);
            let next = match peek_name(chars, *i) {
                Some(x) => x,
                None => lex_error(line, &format!("nom de paramètre attendu après '{}:'", kind)),
            };
            name = next.0;
            end = next.1;
        }
        if RESERVED.contains(&name.as_str()) {
            lex_error(line, &format!("'{}' est un nom réservé", name));
        }
        if params.iter().any(|p| p.name == name) {
            lex_error(line, &format!("deux paramètres portent le même nom : '{}'", name));
        }
        let addr = *next_var;
        let var = match kind.as_str() {
            "V" | "V8" => ParamVar::Num(VarRef { addr, w: 1 }),
            "V16" => ParamVar::Num(VarRef { addr, w: 2 }),
            "V32" => ParamVar::Num(VarRef { addr, w: 4 }),
            "T" => lex_error(line, &format!("indiquez combien de caractères réserver, par exemple T20: {}", name)),
            _ if kind.starts_with('T') && kind[1..].chars().all(|c| c.is_ascii_digit()) => {
                let cap = kind[1..].parse::<usize>().unwrap_or(TAPE_SIZE).min(TAPE_SIZE);
                if cap == 0 {
                    lex_error(line, &format!("indiquez combien de caractères réserver, par exemple T20: {}", name));
                }
                ParamVar::Text(StrRef { addr, cap })
            }
            _ => lex_error(line, &format!("'{}:' : un paramètre se déclare avec V:, V16:, V32: ou T20:", kind)),
        };
        *next_var += match var {
            ParamVar::Num(v) => v.w as usize,
            ParamVar::Text(v) => v.cap + 1,
        };
        if *next_var > TAPE_SIZE {
            lex_error(line, "plus assez de place en mémoire pour ces paramètres");
        }
        params.push(Param { name, var });
        *i = end;
        skip_spaces(chars, i);
        match chars.get(*i) {
            Some(',') => *i += 1,
            Some(')') => {
                *i += 1;
                return params;
            }
            _ => lex_error(line, "',' ou ')' attendu dans la liste des paramètres"),
        }
    }
}

/// Lit une valeur donnée à une fonction et la range dans dst :
/// un nombre, une variable, un calcul (n - 1), ou un texte ("Bonjour " + nom)
fn read_arg(tokens: &mut Vec<Token>, chars: &[char], j: &mut usize, line: usize, consts: &Consts, param: &Param, dst: ParamVar) {
    let text = read_text_part(chars, j, line, consts);
    let dst = match (dst, text) {
        (ParamVar::Text(dst), Some(first)) => {
            let mut parts = vec![first];
            loop {
                skip_spaces(chars, j);
                if *j >= chars.len() || chars[*j] != '+' {
                    break;
                }
                *j += 1;
                skip_spaces(chars, j);
                match read_text_part(chars, j, line, consts) {
                    Some(part) => parts.push(part),
                    None => lex_error(line, "on ne peut coller ensemble que des textes"),
                }
            }
            check_text_fits(&parts, dst, &param.name, line);
            tokens.push(Token { tok: Tok::Text(TextOp::Set(parts, dst)), line });
            return;
        }
        (ParamVar::Text(_), None) => lex_error(line, &format!("le paramètre '{}' attend un texte", param.name)),
        (ParamVar::Num(_), Some(_)) => lex_error(line, &format!("le paramètre '{}' attend un nombre, pas un texte", param.name)),
        (ParamVar::Num(dst), None) => dst,
    };
    if *j < chars.len() && (chars[*j] == '[' || at_machine(chars, *j)) {
        lex_error(line, "une lecture en mémoire se fait avant l'appel : [adr] -> x, puis donnez x à la fonction");
    }
    // une variable, seule ou au début d'un calcul
    if let Some((name, end)) = peek_name(chars, *j) {
        if let Some((Name::Var(src), _)) = consts.get(&name) {
            *j = end;
            skip_spaces(chars, j);
            let shift = *j + 1 < chars.len() && (chars[*j] == '<' || chars[*j] == '>') && chars[*j + 1] == chars[*j];
            if *j < chars.len() && ("+-*/%&|^".contains(chars[*j]) || shift) {
                let op = chars[*j];
                *j += if shift { 2 } else { 1 };
                skip_spaces(chars, j);
                let rhs = read_rhs(chars, j, line, consts, op);
                tokens.push(Token { tok: Tok::Calc(*src, op, rhs, dst), line });
            } else {
                tokens.push(Token { tok: Tok::Copy(*src, dst), line });
            }
            return;
        }
        if !consts.contains_key(&name) {
            lex_error(line, &format!("nom inconnu : '{}'", name));
        }
    }
    // 5 - a : un calcul commence toujours par une variable
    if chars.get(*j).map_or(false, |c| c.is_ascii_digit()) {
        let mut k = *j;
        read_number(chars, &mut k, line);
        skip_spaces(chars, &mut k);
        if k < chars.len() && "+-*/%&|^".contains(chars[k]) {
            k += 1;
            skip_spaces(chars, &mut k);
            if let Some((name, _)) = peek_name(chars, k) {
                if matches!(consts.get(&name), Some((Name::Var(_), _))) {
                    lex_error(line, "un calcul commence par une variable : faites-le avant l'appel (5 -> t, puis t - a -> t)");
                }
            }
        }
    }
    let n = parse_sum(chars, j, line, consts);
    let max = (1i64 << (8 * dst.w as u32)) - 1;
    if n > max {
        let conseil = if dst.w == 1 { "V16: ou V32:" } else { "V32:" };
        let conseil = if dst.w == 4 { String::new() } else { format!(" (déclarez-le avec {})", conseil) };
        lex_error(line, &format!("{} est trop grand pour le paramètre '{}', qui va de 0 à {}{}", n, param.name, max, conseil));
    }
    tokens.push(Token { tok: Tok::Assign(n.rem_euclid(1i64 << 32) as u32, dst), line });
}

/// Deuxième opérande d'un calcul : une variable, ou un nombre / une constante / un calcul entre parenthèses
fn read_rhs(chars: &[char], j: &mut usize, line: usize, consts: &Consts, op: char) -> Rhs {
    match read_operand(chars, j, line, consts) {
        Operand::Cell(a) => Rhs::Cell(a),
        Operand::Value(v) => {
            if (op == '/' || op == '%') && !(1..=u32::MAX as i64).contains(&v) {
                lex_error(line, "le diviseur doit être compris entre 1 et 4294967295");
            }
            Rhs::Num(v.rem_euclid(1i64 << 32) as u32)
        }
    }
}

/// Lit une comparaison : == != <= >= < >   et renvoie son code
fn read_comparison(chars: &[char], j: &mut usize, line: usize) -> char {
    skip_spaces(chars, j);
    let two: String = chars[*j..(*j + 2).min(chars.len())].iter().collect();
    let (cmp, len) = if two == "==" {
        ('e', 2)
    } else if two == "!=" {
        ('n', 2)
    } else if two == "<=" {
        ('L', 2)
    } else if two == ">=" {
        ('G', 2)
    } else if *j < chars.len() && chars[*j] == '<' {
        ('l', 1)
    } else if *j < chars.len() && chars[*j] == '>' {
        ('g', 1)
    } else {
        lex_error(line, "comparaison attendue après la variable : ==, !=, <, >, <= ou >=")
    };
    *j += len;
    cmp
}

/// Lit une condition après "si" ou "tantque" : variable, comparaison, opérande.
/// Renvoie (case de la variable, code de la comparaison, opérande).
fn read_condition(chars: &[char], j: &mut usize, line: usize, consts: &Consts, keyword: &str) -> (VarRef, char, Rhs) {
    skip_spaces(chars, j);

    // 1. une variable
    let name_start = *j;
    while *j < chars.len() && (chars[*j].is_alphanumeric() || chars[*j] == '_') {
        *j += 1;
    }
    let first: String = chars[name_start..*j].iter().collect();
    let src = match consts.get(&first) {
        Some((Name::Var(a), _)) => *a,
        Some((Name::Func(_), _)) => lex_error(
            line,
            &format!("'{}' est une fonction : après '{}', écrivez d'abord une variable", first, keyword),
        ),
        Some(_) => lex_error(
            line,
            &format!("'{}' est une constante : après '{}', écrivez d'abord une variable", first, keyword),
        ),
        None if first.is_empty() || first.starts_with(|c: char| c.is_ascii_digit()) => lex_error(
            line,
            &format!("variable attendue après '{}' (exemple : {} a < b)", keyword, keyword),
        ),
        None => lex_error(line, &format!("variable inconnue : '{}'", first)),
    };

    // 2. une comparaison : == != <= >= < >
    let cmp = read_comparison(chars, j, line);

    // 3. une variable ou un nombre
    skip_spaces(chars, j);
    let rhs = match read_operand(chars, j, line, consts) {
        Operand::Cell(a) => Rhs::Cell(a),
        Operand::Value(v) => {
            if !(0..=u32::MAX as i64).contains(&v) {
                lex_error(line, "la valeur comparée doit être comprise entre 0 et 4294967295");
            }
            Rhs::Num(v as u32)
        }
    };
    (src, cmp, rhs)
}

/// Lit le nom de la variable de destination (après "->") et renvoie sa case.
fn read_dest(chars: &[char], j: &mut usize, line: usize, consts: &Consts) -> VarRef {
    skip_spaces(chars, j);
    if *j >= chars.len() || !(chars[*j].is_alphabetic() || chars[*j] == '_') {
        lex_error(line, "nom de variable attendu après '->'");
    }
    let start = *j;
    while *j < chars.len() && (chars[*j].is_alphanumeric() || chars[*j] == '_') {
        *j += 1;
    }
    let name: String = chars[start..*j].iter().collect();
    if name == "pile" {
        lex_error(line, "'pile' n'est pas permis ici : calculez d'abord dans une variable, puis 'variable -> pile'");
    }
    match consts.get(&name) {
        Some((Name::Var(a), _)) => *a,
        Some((Name::Func(_), _)) => lex_error(
            line,
            &format!("'{}' est une fonction : on ne peut écrire que dans une variable", name),
        ),
        Some((Name::Str(_), _)) => lex_error(
            line,
            &format!("'{}' est une variable de texte : on ne peut y mettre qu'un texte", name),
        ),
        Some(_) => lex_error(
            line,
            &format!("'{}' est une constante : on ne peut écrire que dans une variable", name),
        ),
        None => lex_error(
            line,
            &format!("variable inconnue : '{}' (déclarez-la avec V: {} = 0)", name, name),
        ),
    }
}

/// Lit [adr] à partir de j (qui pointe sur le '['). Renvoie l'adresse et place j après le ']'.
/// Renvoie None si ce n'est pas un accès mémoire (ce sera alors une boucle ordinaire).
fn read_bracket_addr(chars: &[char], j: &mut usize, line: usize, consts: &Consts) -> Option<Addr> {
    let mut k = *j + 1;
    skip_spaces(chars, &mut k);
    if k >= chars.len() {
        return None;
    }
    let addr;
    if chars[k].is_alphabetic() || chars[k] == '_' {
        let start = k;
        while k < chars.len() && (chars[k].is_alphanumeric() || chars[k] == '_') {
            k += 1;
        }
        let name: String = chars[start..k].iter().collect();
        match consts.get(&name) {
            Some((Name::Var(v), _)) => addr = Addr::Var(*v),
            Some((Name::Const(c), _)) => addr = Addr::Const(c.rem_euclid(TAPE_SIZE as i64) as u32),
            Some((Name::Str(_), _)) | Some((Name::Text(_), _)) => lex_error(
                line,
                &format!("'{}' est un texte : l'adresse entre crochets doit être un nombre (prenez l'adresse d'un texte avec '&{} -> a')", name, name),
            ),
            _ => {
                // [zz] -> ... avec zz inconnu : c'est sûrement une faute de frappe
                let mut m = k;
                skip_spaces(chars, &mut m);
                if m < chars.len() && chars[m] == ']' && arrow_ahead(chars, m + 1).is_some() {
                    lex_error(line, &format!("variable inconnue : '{}'", name));
                }
                return None;
            }
        }
    } else if chars[k].is_ascii_digit() {
        let v = parse_term(chars, &mut k, line, false, consts);
        addr = Addr::Const(v.rem_euclid(TAPE_SIZE as i64) as u32);
    } else {
        return None;
    }
    skip_spaces(chars, &mut k);
    if k < chars.len() && chars[k] == ']' {
        *j = k + 1;
        Some(addr)
    } else {
        None
    }
}

/// Vrai si M[ se trouve à la position j
fn at_machine(chars: &[char], j: usize) -> bool {
    j + 1 < chars.len() && chars[j] == 'M' && chars[j + 1] == '['
}

/// Lit M[adr] (j pointe sur le M) : une vraie adresse de la machine
fn read_machine_addr(chars: &[char], j: &mut usize, line: usize, consts: &Consts) -> Addr {
    let bad = || -> ! {
        lex_error(line, "adresse attendue : une variable, une constante ou un nombre, par exemple M[adr] ou M[0xB8000] (pour une adresse calculée, faites d'abord le calcul dans une variable)")
    };
    let mut k = *j + 2;
    skip_spaces(chars, &mut k);
    let mut addr = None;
    if let Some((name, end)) = peek_name(chars, k) {
        match consts.get(&name) {
            Some((Name::Var(v), _)) => {
                addr = Some(Addr::MachineVar(*v));
                k = end;
            }
            None => lex_error(line, &format!("variable inconnue : '{}'", name)),
            _ => {}
        }
    }
    let addr = match addr {
        Some(a) => a,
        None => {
            if k >= chars.len() || chars[k] == ']' {
                bad();
            }
            let v = parse_term(chars, &mut k, line, false, consts);
            if v < 0 || v > u32::MAX as i64 {
                lex_error(line, "adresse trop grande : elle doit tenir sur 32 bits (0 à 0xFFFFFFFF)");
            }
            Addr::MachineConst(v as u32)
        }
    };
    skip_spaces(chars, &mut k);
    if k >= chars.len() || chars[k] != ']' {
        bad();
    }
    *j = k + 1;
    addr
}

/// Destination d'une flèche : une variable, ou la mémoire à une adresse [adr]
enum Dest {
    Stack,
    Var(VarRef),
    Mem(Addr),
}

fn read_dest_or_mem(chars: &[char], j: &mut usize, line: usize, consts: &Consts) -> Dest {
    skip_spaces(chars, j);
    // 'pile' : le dessus de la pile
    if chars[*j..].starts_with(&['p', 'i', 'l', 'e'])
        && !(*j + 4 < chars.len() && (chars[*j + 4].is_alphanumeric() || chars[*j + 4] == '_'))
    {
        *j += 4;
        return Dest::Stack;
    }
    if at_machine(chars, *j) {
        return Dest::Mem(read_machine_addr(chars, j, line, consts));
    }
    if *j < chars.len() && chars[*j] == '[' {
        match read_bracket_addr(chars, j, line, consts) {
            Some(a) => Dest::Mem(a),
            None => lex_error(line, "adresse attendue entre crochets, par exemple [adr]"),
        }
    } else {
        Dest::Var(read_dest(chars, j, line, consts))
    }
}

/// valeur -> variable   ou   valeur -> [adr]   (k pointe sur la flèche). Renvoie la nouvelle position.
fn assign_value(tokens: &mut Vec<Token>, chars: &[char], k: usize, line: usize, consts: &Consts, value: u32) -> usize {
    let mut j = k + 2;
    match read_dest_or_mem(chars, &mut j, line, consts) {
        Dest::Var(dst) => {
            tokens.push(Token { tok: Tok::Assign(value, dst), line });
            if let Some(k2) = arrow_ahead(chars, j) {
                j = k2;
                read_arrows(tokens, chars, &mut j, line, consts, dst);
            }
        }
        Dest::Mem(addr) => {
            if addr.is_machine() && value > 255 {
                lex_error(line, &format!("{} ne tient pas dans une case (0 à 255) : passez par une variable V16: ou V32:", value));
            }
            tokens.push(Token { tok: Tok::StoreNum(value, addr), line });
        }
        Dest::Stack => {
            tokens.push(Token { tok: Tok::PushNum(value), line });
            if arrow_ahead(chars, j).is_some() {
                lex_error(line, "'pile' termine la chaîne de flèches");
            }
        }
    }
    j
}

/// Lit une suite de flèches à partir de j (qui pointe sur le premier "->") :
/// a -> b -> c  copie a dans b, puis b dans c.
fn read_arrows(tokens: &mut Vec<Token>, chars: &[char], j: &mut usize, line: usize, consts: &Consts, mut src: VarRef) {
    loop {
        *j += 2; // on passe "->"
        match read_dest_or_mem(chars, j, line, consts) {
            Dest::Var(dst) => {
                tokens.push(Token { tok: Tok::Copy(src, dst), line });
                src = dst;
                // une autre flèche juste après ?
                let mut k = *j;
                skip_spaces(chars, &mut k);
                if k + 1 < chars.len() && chars[k] == '-' && chars[k + 1] == '>' {
                    *j = k;
                } else {
                    break;
                }
            }
            Dest::Stack => {
                tokens.push(Token { tok: Tok::Push(src), line });
                if arrow_ahead(chars, *j).is_some() {
                    lex_error(line, "'pile' termine la chaîne de flèches");
                }
                break;
            }
            Dest::Mem(addr) => {
                tokens.push(Token { tok: Tok::Store(src, addr), line });
                if arrow_ahead(chars, *j).is_some() {
                    lex_error(line, "une écriture en mémoire termine la chaîne de flèches");
                }
                break;
            }
        }
    }
}

/// Vrai si, à partir de j (après des espaces), il y a une flèche "->"
fn arrow_ahead(chars: &[char], j: usize) -> Option<usize> {
    let mut k = j;
    skip_spaces(chars, &mut k);
    if k + 1 < chars.len() && chars[k] == '-' && chars[k + 1] == '>' {
        Some(k)
    } else {
        None
    }
}

/// Après une valeur n : "=" (affectation) ou une instruction (répétition)
fn finish_number(tokens: &mut Vec<Token>, chars: &[char], i: &mut usize, n: i64, line: usize) {
    if *i < chars.len() && chars[*i] == '=' {
        tokens.push(Token { tok: Tok::Set(n.rem_euclid(256) as usize), line });
        *i += 1;
    } else if *i < chars.len() && REPEATABLE.contains(chars[*i]) {
        if n < 0 {
            lex_error(line, "répétition négative");
        }
        let n = n as usize;
        if n > MAX_REPEAT {
            lex_error(line, &format!("répétition trop grande ({} > {})", n, MAX_REPEAT));
        }
        tokens.push(Token { tok: Tok::Repeat(n, chars[*i]), line });
        *i += 1;
    }
}

fn lex(src: &str) -> Vec<Token> {
    let chars: Vec<char> = src.chars().collect();
    let mut tokens: Vec<Token> = Vec::new();
    let mut consts: Consts = HashMap::new();
    let mut next_var: usize = 0; // prochaine case libre pour une variable
    let mut current_fn: Option<(String, usize, usize)> = None; // fonction en cours : (nom, ligne, numéro)
    let mut fns: Vec<FnInfo> = Vec::new(); // les fonctions définies, dans l'ordre
    let mut hidden: Vec<(String, Option<(Name, usize)>)> = Vec::new(); // noms cachés par les paramètres de la fonction en cours
    let mut i = 0;
    let mut line = 1;

    while i < chars.len() {
        let c = chars[i];

        if c == '\n' {
            line += 1;
            i += 1;
            continue;
        }

        // Commentaire : // jusqu'à la fin de la ligne
        if c == '/' && i + 1 < chars.len() && chars[i + 1] == '/' {
            while i < chars.len() && chars[i] != '\n' {
                i += 1;
            }
            continue;
        }

        // M[adr] -> x : lit une vraie adresse de la machine
        if at_machine(&chars, i) {
            let mut j = i;
            let addr = read_machine_addr(&chars, &mut j, line, &consts);
            let k = match arrow_ahead(&chars, j) {
                Some(k) => k,
                None => lex_error(line, "'->' attendu : écrivez par exemple 'M[adr] -> x' pour lire ou 'x -> M[adr]' pour écrire"),
            };
            j = k + 2;
            skip_spaces(&chars, &mut j);
            if at_machine(&chars, j) || (j < chars.len() && chars[j] == '[') {
                lex_error(line, "copier de mémoire à mémoire n'est pas possible directement : passez par une variable (M[a] -> x -> M[b])");
            }
            let dst = read_dest(&chars, &mut j, line, &consts);
            tokens.push(Token { tok: Tok::Load(addr, dst), line });
            if let Some(k2) = arrow_ahead(&chars, j) {
                j = k2;
                read_arrows(&mut tokens, &chars, &mut j, line, &consts, dst);
            }
            i = j;
            continue;
        }

        // Nombre, caractère ou calcul : 72=  'A'=  7*10=  (2+3)+
        if c.is_ascii_digit() || c == '\'' || c == '(' {
            let n = parse_term(&chars, &mut i, line, false, &consts);
            // 1000 -> total : donne une valeur à une variable (puis 5 -> a -> b recopie en chaîne)
            if let Some(k) = arrow_ahead(&chars, i) {
                i = assign_value(&mut tokens, &chars, k, line, &consts, n.rem_euclid(1i64 << 32) as u32);
                continue;
            }
            // 5 - a -> t : un calcul commence toujours par une variable
            if i < chars.len() && (chars[i] == ' ' || chars[i] == '\t') {
                let mut k = i;
                skip_spaces(&chars, &mut k);
                let double = k + 1 < chars.len() && (chars[k] == '<' || chars[k] == '>') && chars[k + 1] == chars[k];
                if k < chars.len() && ("+-*/%&|^".contains(chars[k]) || double) {
                    k += if double { 2 } else { 1 };
                    skip_spaces(&chars, &mut k);
                    if let Some((name, end)) = peek_name(&chars, k) {
                        if matches!(consts.get(&name), Some((Name::Var(_), _))) && arrow_ahead(&chars, end).is_some() {
                            lex_error(line, "un calcul commence par une variable : mettez d'abord le nombre dedans (5 -> t, puis t - a -> t)");
                        }
                    }
                }
            }
            finish_number(&mut tokens, &chars, &mut i, n, line);
            continue;
        }

        // Texte : "Bonjour\n".
        if c == '"' {
            let mut j = i;
            let text = read_string(&chars, &mut j, line);
            if j < chars.len() && chars[j] == '.' {
                tokens.push(Token { tok: Tok::Print(text), line });
                j += 1;
            } else {
                // "Bob" -> nom    "Bonjour " + nom -> phrase
                read_text_arrows(&mut tokens, &chars, &mut j, line, &consts, Part::Lit(text));
            }
            i = j;
            continue;
        }

        // $nom. affiche un texte    @nom lit une ligne au clavier    (sinon : les instructions $ et @ ordinaires)
        if c == '$' || c == '@' {
            if let Some((name, end)) = peek_name(&chars, i + 1) {
                let dot = end < chars.len() && chars[end] == '.';
                let op = match consts.get(&name) {
                    Some((Name::Text(_), _)) if c == '@' => {
                        lex_error(line, &format!("'{}' est une constante : on ne peut écrire que dans une variable", name))
                    }
                    Some((Name::Text(t), _)) => Some(Tok::Print(t.clone())),
                    Some((Name::Str(v), _)) if c == '@' => Some(Tok::Text(TextOp::Read(*v))),
                    Some((Name::Str(v), _)) => Some(Tok::Text(TextOp::Print(*v))),
                    _ => None,
                };
                if let Some(tok) = op {
                    if c == '$' && !dot {
                        lex_error(line, &format!("écrivez '${}.' (avec le point) pour afficher ce texte", name));
                    }
                    if c == '@' && dot {
                        lex_error(line, &format!("écrivez '@{}' (sans point) pour lire un texte au clavier", name));
                    }
                    tokens.push(Token { tok, line });
                    i = if c == '$' { end + 1 } else { end };
                    continue;
                }
            }
        }

        // &nom -> a : met dans a l'adresse de la variable nom (le numéro de sa première case)
        if c == '&' {
            if let Some((name, end)) = peek_name(&chars, i + 1) {
                let addr = match consts.get(&name) {
                    Some((Name::Var(v), _)) => Some(v.addr),
                    Some((Name::Str(v), _)) => Some(v.addr),
                    Some(_) => lex_error(line, &format!("'{}' n'est pas une variable : elle n'a pas d'adresse", name)),
                    None => None,
                };
                if let Some(addr) = addr {
                    let k = match arrow_ahead(&chars, end) {
                        Some(k) => k,
                        None => lex_error(line, &format!("'->' attendu : écrivez par exemple '&{} -> a'", name)),
                    };
                    let first = tokens.len();
                    i = assign_value(&mut tokens, &chars, k, line, &consts, addr as u32);
                    if let Tok::Assign(_, dst) = &tokens[first].tok {
                        if dst.w == 1 && addr > 255 {
                            lex_error(line, &format!("l'adresse de '{}' ({}) ne tient pas dans une variable V: : utilisez une V16:", name, addr));
                        }
                    }
                    continue;
                }
            }
        }

        // :F ferme la définition d'une fonction
        if c == ':'
            && i + 1 < chars.len()
            && chars[i + 1] == 'F'
            && !(i + 2 < chars.len() && (chars[i + 2].is_alphanumeric() || chars[i + 2] == '_'))
        {
            match current_fn.take() {
                None => lex_error(line, "':F' sans 'F:' (aucune fonction n'est ouverte)"),
                Some((name, _, idx)) => {
                    // les paramètres disparaissent, et les noms qu'ils cachaient reviennent
                    for (param, old) in hidden.drain(..) {
                        match old {
                            Some(value) => consts.insert(param, value),
                            None => consts.remove(&param),
                        };
                    }
                    consts.insert(name, (Name::Func(idx), line));
                    tokens.push(Token { tok: Tok::FnEnd, line });
                }
            }
            i += 2;
            continue;
        }

        // = tout seul : met la case à 0
        if c == '=' {
            tokens.push(Token { tok: Tok::Clear, line });
            i += 1;
            continue;
        }

        // #50. nombre, #7*10. ou #taille. calcul, #age. variable, #. case courante
        if c == '#' {
            let start = i + 1;

            // #. : affiche la case courante en décimal
            if start < chars.len() && chars[start] == '.' {
                tokens.push(Token { tok: Tok::PrintCell(None), line });
                i = start + 1;
                continue;
            }

            let mut j = start;
            while j < chars.len() && chars[j].is_ascii_digit() {
                j += 1;
            }
            let is_name = start < chars.len() && (chars[start].is_alphabetic() || chars[start] == '_');

            // #age. : affiche la valeur d'une variable
            if is_name {
                let mut k = start;
                while k < chars.len() && (chars[k].is_alphanumeric() || chars[k] == '_') {
                    k += 1;
                }
                let name: String = chars[start..k].iter().collect();
                if let Some((Name::Var(addr), _)) = consts.get(&name) {
                    if k < chars.len() && chars[k] == '.' {
                        tokens.push(Token { tok: Tok::PrintCell(Some(*addr)), line });
                        i = k + 1;
                        continue;
                    }
                    lex_error(
                        line,
                        &format!("'{}' est une variable : écrivez '#{}.' pour afficher sa valeur", name, name),
                    );
                }
                if let Some((Name::Str(_), _)) | Some((Name::Text(_), _)) = consts.get(&name) {
                    lex_error(line, &format!("'{}' est un texte : écrivez '${}.' pour l'afficher", name, name));
                }
            }

            if j > start && j < chars.len() && chars[j] == '.' {
                let digits: String = chars[start..j].iter().collect();
                let trimmed = digits.trim_start_matches('0');
                let text = if trimmed.is_empty() { "0".to_string() } else { trimmed.to_string() };
                tokens.push(Token { tok: Tok::Print(text), line });
                i = j + 1;
            } else if start < chars.len()
                && (chars[start] == '(' || chars[start] == '\'' || j > start || is_name)
            {
                let mut k = start;
                let n = parse_term(&chars, &mut k, line, false, &consts);
                if k < chars.len() && chars[k] == '.' {
                    tokens.push(Token { tok: Tok::Print(n.to_string()), line });
                    i = k + 1;
                } else {
                    i = k;
                }
            } else {
                i = j;
            }
            continue;
        }
        
        // Mot : C:nom=valeur, V:nom=valeur, P -> case, constante, ou commentaire
        if c.is_alphabetic() || c == '_' {
            let start = i;
            while i < chars.len() && (chars[i].is_alphanumeric() || chars[i] == '_') {
                i += 1;
            }
            let word: String = chars[start..i].iter().collect();

            // V64: ... n'existe pas : on le dit plutôt que d'ignorer la ligne
            if word.len() > 1
                && word.starts_with('V')
                && word[1..].chars().all(|c| c.is_ascii_digit())
                && !["V8", "V16", "V32"].contains(&word.as_str())
                && i < chars.len()
                && chars[i] == ':'
            {
                lex_error(line, &format!("'{}:' n'existe pas : les largeurs possibles sont V8:, V16: et V32:", word));
            }

            // T: ou T20: déclare une variable de texte (20 = nombre maximum de caractères)
            let is_text_decl = word.starts_with('T') && word[1..].chars().all(|c| c.is_ascii_digit());

            // Définition : C: nom = valeur   V: nom = valeur   T20: nom = "texte"   F: nom ... :F
            if (["C", "V", "V8", "V16", "V32", "F"].contains(&word.as_str()) || is_text_decl) && i < chars.len() && chars[i] == ':' {
                i += 1;
                skip_spaces(&chars, &mut i);
                if i >= chars.len() || !(chars[i].is_alphabetic() || chars[i] == '_') {
                    lex_error(line, &format!("nom attendu après '{}:'", word));
                }
                let name_start = i;
                while i < chars.len() && (chars[i].is_alphanumeric() || chars[i] == '_') {
                    i += 1;
                }
                let name: String = chars[name_start..i].iter().collect();
                if RESERVED.contains(&name.as_str()) {
                    lex_error(line, &format!("'{}' est un nom réservé", name));
                }
                if let Some(&(_, prev)) = consts.get(&name) {
                    lex_error(line, &format!("'{}' est déjà défini (ligne {})", name, prev));
                }

                // F: nom   → début d'une fonction (le corps suit, jusqu'à :F)
                if word == "F" {
                    if let Some((fname, fline, _)) = &current_fn {
                        lex_error(
                            line,
                            &format!("une fonction ne peut pas en contenir une autre ('{}' est ouverte depuis la ligne {})", fname, fline),
                        );
                    }
                    let idx = fns.len();
                    consts.insert(name.clone(), (Name::Func(idx), line));
                    // F: ecrit(ligne, T40: texte)  : les paramètres n'existent que dans la fonction
                    let start = next_var;
                    let mut params = Vec::new();
                    if i < chars.len() && chars[i] == '(' {
                        params = read_params(&chars, &mut i, line, &mut next_var);
                    }
                    for p in &params {
                        if p.name == name {
                            lex_error(line, &format!("un paramètre ne peut pas porter le nom de sa fonction : '{}'", name));
                        }
                        let value = match p.var {
                            ParamVar::Num(v) => Name::Var(v),
                            ParamVar::Text(v) => Name::Str(v),
                        };
                        hidden.push((p.name.clone(), consts.insert(p.name.clone(), (value, line))));
                    }
                    fns.push(FnInfo { params, start, len: next_var - start, tmp: None });
                    current_fn = Some((name, line, idx));
                    tokens.push(Token { tok: Tok::FnStart(idx), line });
                    continue;
                }
                if let Some((fname, fline, _)) = &current_fn {
                    lex_error(
                        line,
                        &format!(
                            "'{}:' n'est pas permis dans la fonction '{}' (ligne {}) : déclarez-le avant la fonction",
                            word, fname, fline
                        ),
                    );
                }
                // largeur d'une variable en octets : V (ou V8) = 1, V16 = 2, V32 = 4
                let var_w: Option<u8> = match word.as_str() {
                    "V" | "V8" => Some(1),
                    "V16" => Some(2),
                    "V32" => Some(4),
                    _ => None,
                };

                skip_spaces(&chars, &mut i);
                if i >= chars.len() || chars[i] != '=' {
                    lex_error(line, &format!("'=' attendu après '{}: {}'", word, name));
                }
                i += 1;
                skip_spaces(&chars, &mut i);

                // T20: nom = "David"    variable de texte
                if is_text_decl {
                    let text = match read_text_value(&chars, &mut i, line, &consts) {
                        Some(t) => t,
                        None => lex_error(line, &format!("texte attendu : {}: {} = \"...\"", word, name)),
                    };
                    let cap = if word == "T" { text.len() } else { word[1..].parse::<usize>().unwrap_or(usize::MAX) };
                    if cap == 0 {
                        lex_error(line, &format!("indiquez combien de caractères réserver, par exemple T20: {} = \"\"", name));
                    }
                    if cap >= TAPE_SIZE || next_var + cap + 1 > TAPE_SIZE {
                        lex_error(line, "plus assez de place en mémoire pour cette variable de texte");
                    }
                    let var = StrRef { addr: next_var, cap };
                    next_var += cap + 1; // + 1 pour le 0 final
                    let parts = vec![Part::Lit(text)];
                    check_text_fits(&parts, var, &name, line);
                    consts.insert(name, (Name::Str(var), line));
                    tokens.push(Token { tok: Tok::Goto(var.addr), line });
                    tokens.push(Token { tok: Tok::Text(TextOp::Set(parts, var)), line });
                    continue;
                }
                // C: chien = caniche    constante de texte
                if word == "C" {
                    if let Some(text) = read_text_value(&chars, &mut i, line, &consts) {
                        consts.insert(name, (Name::Text(text), line));
                        continue;
                    }
                }

                let value = parse_term(&chars, &mut i, line, false, &consts);

                if let Some(w) = var_w {
                    // on réserve les prochaines cases, on se place sur la première et on y met la valeur
                    if next_var + w as usize > TAPE_SIZE {
                        lex_error(line, "trop de variables");
                    }
                    let var = VarRef { addr: next_var, w };
                    next_var += w as usize;
                    consts.insert(name, (Name::Var(var), line));
                    tokens.push(Token { tok: Tok::Goto(var.addr), line });
                    if w == 1 {
                        tokens.push(Token { tok: Tok::Set(value.rem_euclid(256) as usize), line });
                    } else {
                        tokens.push(Token { tok: Tok::Assign(value.rem_euclid(1i64 << 32) as u32, var), line });
                    }
                } else {
                    consts.insert(name, (Name::Const(value), line));
                }
                continue;
            }

            // MODIFIÉ : P -> 17   ou   P -> constante   ou   P -> variable
            if word == "P" {
                let mut j = i;
                while j < chars.len() && chars[j] == ' ' {
                    j += 1;
                }
                if j + 1 < chars.len() && chars[j] == '-' && chars[j + 1] == '>' {
                    j += 2;
                    while j < chars.len() && chars[j] == ' ' {
                        j += 1;
                    }
                    if j < chars.len()
                        && (chars[j].is_ascii_digit()
                            || chars[j] == '\''
                            || chars[j] == '('
                            || chars[j].is_alphabetic()
                            || chars[j] == '_')
                    {
                        // NOUVEAU : un nom de variable ?
                        if chars[j].is_alphabetic() || chars[j] == '_' {
                            let mut k = j;
                            while k < chars.len() && (chars[k].is_alphanumeric() || chars[k] == '_') {
                                k += 1;
                            }
                            let name: String = chars[j..k].iter().collect();
                            if let Some((Name::Var(addr), _)) = consts.get(&name) {
                                tokens.push(Token { tok: Tok::Goto(addr.addr), line });
                                i = k;
                                continue;
                            }
                            if let Some((Name::Str(v), _)) = consts.get(&name) {
                                tokens.push(Token { tok: Tok::Goto(v.addr), line });
                                i = k;
                                continue;
                            }
                        }
                        // sinon : nombre, calcul ou constante
                        let mut k = j;
                        let n = parse_term(&chars, &mut k, line, false, &consts);
                        if n < 0 {
                            lex_error(line, "numéro de case négatif");
                        }
                        tokens.push(Token { tok: Tok::Goto(n as usize), line });
                        i = k;
                    }
                }
                continue;
            }

            // Conditions : si a < b ... sinon ... fin
            if word == "sinon" {
                tokens.push(Token { tok: Tok::Else, line });
                continue;
            }
            if word == "fin" {
                tokens.push(Token { tok: Tok::End, line });
                continue;
            }
            if word == "si" || word == "sinonsi" || word == "tantque" {
                if word == "sinonsi" {
                    tokens.push(Token { tok: Tok::ElseIf, line });
                }
                let mut j = i;
                if let Some((src, cmp, rhs)) = read_text_condition(&chars, &mut j, line, &consts, &word) {
                    let op = if word != "tantque" { TextOp::If(src, cmp, rhs) } else { TextOp::While(src, cmp, rhs) };
                    tokens.push(Token { tok: Tok::Text(op), line });
                    i = j;
                    continue;
                }
                let (src, cmp, rhs) = read_condition(&chars, &mut j, line, &consts, &word);
                let tok = if word != "tantque" { Tok::If(src, cmp, rhs) } else { Tok::While(src, cmp, rhs) };
                tokens.push(Token { tok, line });
                i = j;
                continue;
            }

            // pile -> x : dépile dans x
            if word == "pile" {
                match arrow_ahead(&chars, i) {
                    Some(k) => {
                        let mut j = k + 2;
                        let dst = read_dest(&chars, &mut j, line, &consts);
                        tokens.push(Token { tok: Tok::Pop(dst), line });
                        if let Some(k2) = arrow_ahead(&chars, j) {
                            j = k2;
                            read_arrows(&mut tokens, &chars, &mut j, line, &consts, dst);
                        }
                        i = j;
                    }
                    None => lex_error(line, "'pile' s'utilise avec une flèche : 'x -> pile' ou 'pile -> x'"),
                }
                continue;
            }

            // Appel d'une fonction : son nom suffit (une fonction peut s'appeler elle-même)
            if let Some((Name::Func(f), _)) = consts.get(&word) {
                let f = *f;
                let expected = fns[f].params.len();
                let names: Vec<&str> = fns[f].params.iter().map(|p| p.name.as_str()).collect();
                let model = if expected == 0 { word.clone() } else { format!("{}({})", word, names.join(", ")) };
                if i >= chars.len() || chars[i] != '(' {
                    if expected > 0 {
                        lex_error(line, &format!("la fonction '{}' attend des valeurs : {}", word, model));
                    }
                    tokens.push(Token { tok: Tok::Call(f), line });
                    continue;
                }

                // ecrit(5, 25, "Bonjour") : on range chaque valeur dans son paramètre, puis on appelle
                let start = fns[f].start;
                let len = fns[f].len;
                let recursive = expected > 0 && matches!(&current_fn, Some((_, _, idx)) if *idx == f);
                if recursive && fns[f].tmp.is_none() {
                    fns[f].tmp = Some(next_var);
                    next_var += len;
                    if next_var > TAPE_SIZE {
                        lex_error(line, "plus assez de place en mémoire pour ces paramètres");
                    }
                }
                let offset = if recursive { fns[f].tmp.unwrap() - start } else { 0 };
                let mut j = i + 1;
                skip_spaces(&chars, &mut j);
                let mut count = 0;
                if j < chars.len() && chars[j] == ')' {
                    j += 1;
                } else {
                    loop {
                        if count >= expected {
                            lex_error(line, &format!("trop de valeurs pour la fonction '{}' : elle s'appelle avec {}", word, model));
                        }
                        skip_spaces(&chars, &mut j);
                        let param = fns[f].params[count].clone();
                        read_arg(&mut tokens, &chars, &mut j, line, &consts, &param, param.var.shift(offset));
                        count += 1;
                        skip_spaces(&chars, &mut j);
                        match chars.get(j) {
                            Some(',') => j += 1,
                            Some(')') => {
                                j += 1;
                                break;
                            }
                            _ => lex_error(line, &format!("',' ou ')' attendu après la valeur de '{}' (un seul calcul par valeur, comme n - 1)", param.name)),
                        }
                    }
                }
                if count < expected {
                    lex_error(line, &format!("il manque {} valeur(s) à la fonction '{}' : {}", expected - count, word, model));
                }
                i = j;
                if recursive {
                    tokens.push(Token { tok: Tok::CallSelf(f, start, start + offset, len), line });
                } else {
                    tokens.push(Token { tok: Tok::Call(f), line });
                }
                continue;
            }
            // ecrti(5) : fonction inconnue
            if i < chars.len() && chars[i] == '(' && !consts.contains_key(&word) {
                lex_error(line, &format!("fonction inconnue : '{}' (une fonction se définit avant d'être appelée)", word));
            }

            // Texte : nom -> copie    prenom + nom -> phrase
            let mut j = start;
            if let Some(part) = read_text_part(&chars, &mut j, line, &consts) {
                if !read_text_arrows(&mut tokens, &chars, &mut j, line, &consts, part) {
                    lex_error(line, &format!("'{}' est un texte : écrivez '${}.' pour l'afficher, ou '{} -> autre' pour le copier", word, word, word));
                }
                i = j;
                continue;
            }

            // zz + 1 -> a  avec zz inconnu : même chose
            if !consts.contains_key(&word) {
                let mut k = i;
                skip_spaces(&chars, &mut k);
                let double = k + 1 < chars.len() && (chars[k] == '<' || chars[k] == '>') && chars[k + 1] == chars[k];
                if k < chars.len() && ("+-*/%&|^".contains(chars[k]) || double) {
                    k += if double { 2 } else { 1 };
                    skip_spaces(&chars, &mut k);
                    let from = k;
                    while k < chars.len() && (chars[k].is_alphanumeric() || chars[k] == '_') {
                        k += 1;
                    }
                    if k > from {
                        if let Some(a) = arrow_ahead(&chars, k) {
                            let mut m = a + 2;
                            skip_spaces(&chars, &mut m);
                            if let Some((dst, _)) = peek_name(&chars, m) {
                                if matches!(consts.get(&dst), Some((Name::Var(_), _))) {
                                    lex_error(line, &format!("variable inconnue : '{}' (un paramètre n'existe que dans sa fonction)", word));
                                }
                            }
                        }
                    }
                }
            }

            // Nom inconnu devant une flèche vers une variable : c'est une faute de frappe, pas un commentaire
            if !consts.contains_key(&word) {
                if let Some(k) = arrow_ahead(&chars, i) {
                    let mut m = k + 2;
                    skip_spaces(&chars, &mut m);
                    if let Some((dst, _)) = peek_name(&chars, m) {
                        match consts.get(&dst) {
                            Some((Name::Str(_), _)) => lex_error(
                                line,
                                &format!("nom inconnu : '{}' (pour un texte, mettez des guillemets : \"{}\" -> {})", word, word, dst),
                            ),
                            Some((Name::Var(_), _)) => lex_error(line, &format!("variable inconnue : '{}'", word)),
                            _ => {}
                        }
                    }
                }
            }

            // Nom connu : une constante s'utilise comme un nombre
            // (une variable donne ici une erreur explicite)
            if consts.contains_key(&word) {
                // age -> copie  (a -> b -> c en chaîne)   ou   taille -> total  (une constante)
                let mut j = i;
                skip_spaces(&chars, &mut j);
                if let Some(k) = arrow_ahead(&chars, i) {
                    match consts.get(&word) {
                        Some((Name::Var(a), _)) => {
                            let a = *a;
                            let mut j = k;
                            read_arrows(&mut tokens, &chars, &mut j, line, &consts, a);
                            i = j;
                        }
                        Some((Name::Const(v), _)) => {
                            let value = v.rem_euclid(1i64 << 32) as u32;
                            i = assign_value(&mut tokens, &chars, k, line, &consts, value);
                        }
                        _ => {}
                    }
                    continue;
                }
                // a + b -> total   (a doit être une variable)
                let is_shift = j + 1 < chars.len() && (chars[j] == '<' || chars[j] == '>') && chars[j + 1] == chars[j];
                if j < chars.len()
                    && ("+-*/%&|^".contains(chars[j]) || is_shift)
                    && !(chars[j] == '/' && j + 1 < chars.len() && chars[j + 1] == '/')
                {
                    if let Some((Name::Var(src), _)) = consts.get(&word) {
                        let src = *src;
                        let op = chars[j];
                        j += if is_shift { 2 } else { 1 };
                        skip_spaces(&chars, &mut j);

                        // deuxième opérande : une variable, ou un nombre / une constante / un calcul
                        let rhs = read_rhs(&chars, &mut j, line, &consts, op);

                        skip_spaces(&chars, &mut j);
                        if !(j + 1 < chars.len() && chars[j] == '-' && chars[j + 1] == '>') {
                            lex_error(line, "'->' attendu : écrivez par exemple 'a + b -> total'");
                        }
                        j += 2;
                        let dst = read_dest(&chars, &mut j, line, &consts);
                        if arrow_ahead(&chars, j).is_some() {
                            lex_error(line, "un calcul s'écrit avec une seule flèche : 'a + b -> total'");
                        }
                        tokens.push(Token { tok: Tok::Calc(src, op, rhs, dst), line });
                        i = j;
                        continue;
                    }
                }
                i = start;
                let n = parse_term(&chars, &mut i, line, false, &consts);
                finish_number(&mut tokens, &chars, &mut i, n, line);
            }
            // sinon : mot inconnu, c'est un commentaire
            continue;
        }

        // [adr] -> x : lit la case dont le numéro est dans adr (sinon, c'est une boucle ordinaire)
        if c == '[' {
            let mut j = i;
            if let Some(addr) = read_bracket_addr(&chars, &mut j, line, &consts) {
                if let Some(k) = arrow_ahead(&chars, j) {
                    let mut j2 = k + 2;
                    skip_spaces(&chars, &mut j2);
                    if at_machine(&chars, j2) || (j2 < chars.len() && chars[j2] == '[') {
                        lex_error(line, "copier de mémoire à mémoire n'est pas possible directement : passez par une variable ([a] -> x -> [b])");
                    }
                    let dst = read_dest(&chars, &mut j2, line, &consts);
                    tokens.push(Token { tok: Tok::Load(addr, dst), line });
                    if let Some(k2) = arrow_ahead(&chars, j2) {
                        j2 = k2;
                        read_arrows(&mut tokens, &chars, &mut j2, line, &consts, dst);
                    }
                    i = j2;
                    continue;
                }
            }
        }

        // Instruction Brainfuck simple
        if BF_CHARS.contains(c) {
            tokens.push(Token { tok: Tok::Instr(c), line });
        }
        i += 1;
    }
    if let Some((name, l, _)) = &current_fn {
        lex_error(*l, &format!("la fonction '{}' n'est jamais fermée (il manque ':F')", name));
    }
    tokens
}

fn check_brackets(tokens: &[Token]) {
    // pile des blocs ouverts : (genre, ligne, 'sinon' déjà vu ?)
    // genre : '[' boucle crochets, 's' un "si", 't' un "tantque", 'f' une fonction
    let mut stack: Vec<(char, usize, bool)> = Vec::new();
    let mut after_elseif = false; // la condition d'un "sinonsi" n'ouvre pas de nouveau bloc
    for t in tokens {
        if after_elseif {
            after_elseif = false;
            continue;
        }
        match &t.tok {
            Tok::ElseIf => {
                match stack.last() {
                    Some(('s', _, false)) => {}
                    Some(('s', l, _)) => {
                        eprintln!("Erreur ligne {} : 'sinonsi' après le 'sinon' du 'si' de la ligne {} : 'sinon' doit être le dernier", t.line, l);
                        exit(1);
                    }
                    Some(('t', l, _)) => {
                        eprintln!("Erreur ligne {} : 'sinonsi' dans le 'tantque' de la ligne {} : 'sinonsi' n'existe que pour 'si'", t.line, l);
                        exit(1);
                    }
                    _ => {
                        eprintln!("Erreur ligne {} : 'sinonsi' sans 'si'", t.line);
                        exit(1);
                    }
                }
                after_elseif = true;
            }
            Tok::Instr('[') => stack.push(('[', t.line, false)),
            Tok::Instr(']') => match stack.pop() {
                None => {
                    eprintln!("Erreur ligne {} : ']' sans '['", t.line);
                    exit(1);
                }
                Some(('s', l, _)) => {
                    eprintln!("Erreur ligne {} : ']' alors que le 'si' de la ligne {} n'est pas fermé (il manque 'fin')", t.line, l);
                    exit(1);
                }
                Some(('t', l, _)) => {
                    eprintln!("Erreur ligne {} : ']' alors que le 'tantque' de la ligne {} n'est pas fermé (il manque 'fin')", t.line, l);
                    exit(1);
                }
                Some(('f', l, _)) => {
                    eprintln!("Erreur ligne {} : ']' sans '[' dans la fonction de la ligne {}", t.line, l);
                    exit(1);
                }
                Some(_) => {}
            },
            Tok::FnStart(_) => {
                if let Some((_, l, _)) = stack.last() {
                    eprintln!("Erreur ligne {} : une fonction se définit en dehors de toute boucle ou condition (bloc ouvert ligne {})", t.line, l);
                    exit(1);
                }
                stack.push(('f', t.line, false));
            }
            Tok::FnEnd => match stack.pop() {
                Some(('f', _, _)) => {}
                Some((kind, l, _)) => {
                    let nom = match kind {
                        's' => "le 'si'",
                        't' => "le 'tantque'",
                        _ => "la boucle '['",
                    };
                    eprintln!("Erreur ligne {} : ':F' alors que {} de la ligne {} n'est pas fermé", t.line, nom, l);
                    exit(1);
                }
                None => {
                    eprintln!("Erreur ligne {} : ':F' sans 'F:'", t.line);
                    exit(1);
                }
            },
            Tok::If(..) | Tok::Text(TextOp::If(..)) => stack.push(('s', t.line, false)),
            Tok::While(..) | Tok::Text(TextOp::While(..)) => stack.push(('t', t.line, false)),
            Tok::Else => match stack.last_mut() {
                Some(('s', l, seen)) => {
                    if *seen {
                        eprintln!("Erreur ligne {} : deuxième 'sinon' pour le 'si' de la ligne {}", t.line, l);
                        exit(1);
                    }
                    *seen = true;
                }
                Some(('t', l, _)) => {
                    eprintln!("Erreur ligne {} : 'sinon' dans le 'tantque' de la ligne {} : 'sinon' n'existe que pour 'si'", t.line, l);
                    exit(1);
                }
                _ => {
                    eprintln!("Erreur ligne {} : 'sinon' sans 'si'", t.line);
                    exit(1);
                }
            },
            Tok::End => match stack.pop() {
                Some(('s', _, _)) | Some(('t', _, _)) => {}
                Some(('[', l, _)) => {
                    eprintln!("Erreur ligne {} : 'fin' alors que la boucle '[' de la ligne {} n'est pas fermée", t.line, l);
                    exit(1);
                }
                _ => {
                    eprintln!("Erreur ligne {} : 'fin' sans 'si' ni 'tantque'", t.line);
                    exit(1);
                }
            },
            _ => {}
        }
    }
    if let Some((kind, line, _)) = stack.last() {
        match kind {
            's' => eprintln!("Erreur : le 'si' de la ligne {} n'est jamais fermé (il manque 'fin')", line),
            't' => eprintln!("Erreur : le 'tantque' de la ligne {} n'est jamais fermé (il manque 'fin')", line),
            'f' => eprintln!("Erreur : la fonction de la ligne {} n'est jamais fermée (il manque ':F')", line),
            _ => {
                let n = stack.iter().filter(|(k, _, _)| *k == '[').count();
                eprintln!("Erreur : {} '[' non fermé(s) (le dernier à la ligne {})", n, line);
            }
        }
        exit(1);
    }
}

/// Remplace chaque "sinonsi" par "sinon si", et ajoute les "fin" correspondants :
///     si A ... sinonsi B ... sinon ... fin     devient     si A ... sinon si B ... sinon ... fin fin
/// (à appeler après check_brackets : les blocs sont donc bien formés)
fn expand_elseif(tokens: Vec<Token>) -> Vec<Token> {
    let mut out: Vec<Token> = Vec::new();
    let mut extra: Vec<usize> = Vec::new(); // pour chaque bloc ouvert : nombre de "fin" à ajouter
    let mut after_elseif = false;
    for t in tokens {
        match &t.tok {
            Tok::ElseIf => {
                *extra.last_mut().unwrap() += 1;
                after_elseif = true;
                out.push(Token { tok: Tok::Else, line: t.line });
                continue;
            }
            Tok::If(..) | Tok::While(..) | Tok::Text(TextOp::If(..)) | Tok::Text(TextOp::While(..)) => {
                if !after_elseif {
                    extra.push(0);
                }
            }
            Tok::End => {
                for _ in 0..extra.pop().unwrap() {
                    out.push(Token { tok: Tok::End, line: t.line });
                }
            }
            _ => {}
        }
        after_elseif = false;
        out.push(t);
    }
    out
}

/// Écriture d'une adresse dans le texte interne : v12x2 (variable) ou k100 (nombre fixe)
fn enc_addr(a: &Addr) -> String {
    match a {
        Addr::Var(v) => format!("v{}", v.enc()),
        Addr::Const(c) => format!("k{}", c),
        Addr::MachineVar(v) => format!("V{}", v.enc()),
        Addr::MachineConst(c) => format!("K{}", c),
    }
}

fn dec_addr(s: &str) -> Addr {
    if let Some(rest) = s.strip_prefix('v') {
        Addr::Var(VarRef::dec(rest))
    } else if let Some(rest) = s.strip_prefix('V') {
        Addr::MachineVar(VarRef::dec(rest))
    } else if let Some(rest) = s.strip_prefix('K') {
        Addr::MachineConst(rest.parse().unwrap())
    } else {
        Addr::Const(s[1..].parse().unwrap())
    }
}

fn lower(tokens: &[Token]) -> (String, Vec<String>, Vec<TextOp>) {
    let mut out = String::new();
    let mut texts: Vec<String> = Vec::new();
    let mut text_ops: Vec<TextOp> = Vec::new();
    for t in tokens {
        match &t.tok {
            Tok::Instr(c) => out.push(*c),
            Tok::Repeat(n, c) => {
                for _ in 0..*n {
                    out.push(*c);
                }
            }
            Tok::Set(n) => {
                out.push_str("[-]");
                for _ in 0..(*n % 256) {
                    out.push('+');
                }
            }
            Tok::Clear => out.push_str("[-]"),
            Tok::Print(s) => {
                out.push('#');
                out.push_str(&texts.len().to_string()); // numéro du texte
                out.push('.');
                texts.push(s.clone());
            }
            Tok::Goto(n) => {
                out.push('^');
                out.push_str(&n.to_string());
                out.push(' ');
            }
            Tok::PrintCell(Some(v)) => {
                out.push('~');
                out.push_str(&v.enc());
                out.push(' ');
            }
            Tok::PrintCell(None) => out.push_str("~ "),
            Tok::Calc(src, op, rhs, dst) => {
                let code = match op {
                    '+' => 'a',
                    '-' => 's',
                    '*' => 'm',
                    '/' => 'd',
                    '&' => 'n',
                    '|' => 'o',
                    '^' => 'x',
                    '<' => 'l',
                    '>' => 'h',
                    _ => 'r',
                };
                let (kind, val) = match rhs {
                    Rhs::Cell(v) => ('c', v.enc()),
                    Rhs::Num(n) => ('n', n.to_string()),
                };
                out.push_str(&format!("?{}:{}:{}{}:{} ", src.enc(), code, kind, val, dst.enc()));
            }
            Tok::If(src, cmp, rhs) => {
                let (kind, val) = match rhs {
                    Rhs::Cell(v) => ('c', v.enc()),
                    Rhs::Num(n) => ('n', n.to_string()),
                };
                out.push_str(&format!("!{}:{}:{}{} ", src.enc(), cmp, kind, val));
            }
            Tok::While(src, cmp, rhs) => {
                let (kind, val) = match rhs {
                    Rhs::Cell(v) => ('c', v.enc()),
                    Rhs::Num(n) => ('n', n.to_string()),
                };
                out.push_str(&format!("%{}:{}:{}{} ", src.enc(), cmp, kind, val));
            }
            Tok::FnStart(idx) => {
                out.push('(');
                out.push_str(&idx.to_string());
                out.push(' ');
            }
            Tok::FnEnd => out.push_str(") "),
            Tok::CallSelf(f, start, tmp, len) => {
                out.push_str(&format!("S{}:{}:{}:{} ", f, start, tmp, len));
            }
            Tok::Call(idx) => {
                out.push('*');
                out.push_str(&idx.to_string());
                out.push(' ');
            }
            Tok::Text(op) => {
                out.push_str(&format!("\"{} ", text_ops.len())); // numéro de l'opération
                text_ops.push(op.clone());
            }
            Tok::ElseIf => {} // déjà remplacé par expand_elseif
            Tok::Else => out.push_str("| "),
            Tok::End => out.push_str("; "),
            Tok::Copy(src, dst) => {
                out.push_str(&format!("&{}:{} ", src.enc(), dst.enc()));
            }
            Tok::Push(v) => out.push_str(&format!("_{} ", v.enc())),
            Tok::PushNum(n) => out.push_str(&format!("\\{} ", n)),
            Tok::Pop(v) => out.push_str(&format!("/{} ", v.enc())),
            Tok::Load(addr, dst) => {
                out.push_str(&format!("{{{}:{} ", enc_addr(addr), dst.enc()));
            }
            Tok::Store(src, addr) => {
                out.push_str(&format!("}}{}:{} ", src.enc(), enc_addr(addr)));
            }
            Tok::StoreNum(value, addr) => {
                out.push_str(&format!("`{}:{} ", value, enc_addr(addr)));
            }
            Tok::Assign(value, dst) => {
                out.push_str(&format!("={}:{} ", value, dst.enc()));
            }
        }
    }
    (out, texts, text_ops)
}
/* ── Compilation vers IR optimisé ── */
fn compile_to_ir(src: &str, texts: Vec<String>, text_ops: Vec<TextOp>) -> Program {
    let mut p = Program::new();
    p.numbers = texts;
    p.texts = text_ops;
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
                // Après '#', les chiffres sont le numéro du texte à afficher
                let mut j = i + 1;
                let mut idx: usize = 0;
                while j < bytes.len() && bytes[j].is_ascii_digit() {
                    idx = idx * 10 + (bytes[j] - b'0') as usize;
                    j += 1;
                }
                if j < bytes.len() && bytes[j] == b'.' {
                    p.emit(OpKind::PrintNum, idx as i32);
                    j += 1;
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

            '?' => {
                // ?src:op:<c|n>valeur:dst  → un calcul
                let end = bytes[i..].iter().position(|&b| b == b' ').map(|k| i + k).unwrap_or(bytes.len());
                let body = std::str::from_utf8(&bytes[i + 1..end]).unwrap();
                let f: Vec<&str> = body.split(':').collect();
                let op = match f[1] {
                    "a" => '+',
                    "s" => '-',
                    "m" => '*',
                    "d" => '/',
                    "n" => '&',
                    "o" => '|',
                    "x" => '^',
                    "l" => '<',
                    "h" => '>',
                    _ => '%',
                };
                let rhs = if f[2].starts_with('c') {
                    Rhs::Cell(VarRef::dec(&f[2][1..]))
                } else {
                    Rhs::Num(f[2][1..].parse().unwrap())
                };
                p.calcs.push(Calc {
                    src: VarRef::dec(f[0]),
                    op,
                    rhs,
                    dst: VarRef::dec(f[3]),
                });
                let index = (p.calcs.len() - 1) as i32;
                p.emit(OpKind::Calc, index);
                i = end;
                continue;
            }

            '!' | '%' => {
                // !src:cmp:<c|n>valeur  → début d'un "si"   (% : début d'un "tantque")
                let end = bytes[i..].iter().position(|&b| b == b' ').map(|k| i + k).unwrap_or(bytes.len());
                let body = std::str::from_utf8(&bytes[i + 1..end]).unwrap();
                let f: Vec<&str> = body.split(':').collect();
                let rhs = if f[2].starts_with('c') {
                    Rhs::Cell(VarRef::dec(&f[2][1..]))
                } else {
                    Rhs::Num(f[2][1..].parse().unwrap())
                };
                p.conds.push(Cond {
                    src: VarRef::dec(f[0]),
                    cmp: f[1].chars().next().unwrap(),
                    rhs,
                });
                let index = (p.conds.len() - 1) as i32;
                p.emit(if c == '!' { OpKind::If } else { OpKind::While }, index);
                i = end;
                continue;
            }

            '(' | '*' | '"' => {
                // (n  début de la fonction n     *n  appel de la fonction n     "n  opération de texte n
                let mut j = i + 1;
                let mut n: usize = 0;
                while j < bytes.len() && bytes[j].is_ascii_digit() {
                    n = n.saturating_mul(10).saturating_add((bytes[j] - b'0') as usize);
                    j += 1;
                }
                let kind = match c {
                    '(' => OpKind::FnStart,
                    '*' => OpKind::Call,
                    _ => OpKind::Text,
                };
                p.emit(kind, n as i32);
                i = j;
                continue;
            }
            ')' => p.emit(OpKind::FnEnd, 0),

            'S' => {
                // Sf:start:tmp:len   la fonction f s'appelle elle-même avec de nouveaux paramètres
                let end = bytes[i..].iter().position(|&b| b == b' ').map(|k| i + k).unwrap_or(bytes.len());
                let body = std::str::from_utf8(&bytes[i + 1..end]).unwrap();
                let f: Vec<usize> = body.split(':').map(|x| x.parse().unwrap()).collect();
                p.self_calls.push((f[1], f[2], f[3]));
                let index = p.self_calls.len() as i32;
                p.emit(OpKind::Call, f[0] as i32);
                p.ops.last_mut().unwrap().arg2 = index; // 0 : appel ordinaire
                i = end;
                continue;
            }

            '|' => p.emit(OpKind::Else, 0),
            ';' => p.emit(OpKind::EndIf, 0),

            '&' => {
                // &src:dst  → copie d'une variable dans une autre
                let end = bytes[i..].iter().position(|&b| b == b' ').map(|k| i + k).unwrap_or(bytes.len());
                let body = std::str::from_utf8(&bytes[i + 1..end]).unwrap();
                let f: Vec<&str> = body.split(':').collect();
                let (src, dst) = (VarRef::dec(f[0]), VarRef::dec(f[1]));
                p.ops.push(Op {
                    kind: OpKind::Copy,
                    arg: src.addr as i32,
                    arg2: dst.addr as i32,
                    arg3: src.w as i32 * 16 + dst.w as i32, // largeurs : source * 16 + destination
                });
                i = end;
                continue;
            }

            '_' | '\\' | '/' => {
                // _var push   \valeur push d'un nombre   /var pop
                let end = bytes[i..].iter().position(|&b| b == b' ').map(|k| i + k).unwrap_or(bytes.len());
                let body = std::str::from_utf8(&bytes[i + 1..end]).unwrap();
                let dummy = VarRef { addr: 0, w: 1 };
                let m = match c {
                    '_' => MemOp { kind: 'P', addr: Addr::Const(0), var: VarRef::dec(body), value: 0 },
                    '/' => MemOp { kind: 'O', addr: Addr::Const(0), var: VarRef::dec(body), value: 0 },
                    _ => MemOp { kind: 'Q', addr: Addr::Const(0), var: dummy, value: body.parse().unwrap() },
                };
                p.mems.push(m);
                let index = (p.mems.len() - 1) as i32;
                p.emit(OpKind::Mem, index);
                i = end;
                continue;
            }

            '{' | '}' | '`' => {
                // {adr:var  lecture    }var:adr  écriture    `valeur:adr  écriture d'un nombre
                let end = bytes[i..].iter().position(|&b| b == b' ').map(|k| i + k).unwrap_or(bytes.len());
                let body = std::str::from_utf8(&bytes[i + 1..end]).unwrap();
                let f: Vec<&str> = body.split(':').collect();
                let dummy = VarRef { addr: 0, w: 1 };
                let m = match c {
                    '{' => MemOp { kind: 'L', addr: dec_addr(f[0]), var: VarRef::dec(f[1]), value: 0 },
                    '}' => MemOp { kind: 'S', addr: dec_addr(f[1]), var: VarRef::dec(f[0]), value: 0 },
                    _ => MemOp { kind: 'N', addr: dec_addr(f[1]), var: dummy, value: f[0].parse().unwrap() },
                };
                p.mems.push(m);
                let index = (p.mems.len() - 1) as i32;
                p.emit(OpKind::Mem, index);
                i = end;
                continue;
            }

            '=' => {
                // =valeur:dst  → met une valeur dans une variable
                let end = bytes[i..].iter().position(|&b| b == b' ').map(|k| i + k).unwrap_or(bytes.len());
                let body = std::str::from_utf8(&bytes[i + 1..end]).unwrap();
                let f: Vec<&str> = body.split(':').collect();
                let value: u32 = f[0].parse().unwrap();
                let dst = VarRef::dec(f[1]);
                p.ops.push(Op {
                    kind: OpKind::SetVar,
                    arg: dst.addr as i32,
                    arg2: dst.w as i32,
                    arg3: value as i32, // la valeur, en 32 bits
                });
                i = end;
                continue;
            }

            '~' => {
                // ~  : affiche la case courante    ~addrxw  : affiche une variable
                let end = bytes[i..].iter().position(|&b| b == b' ').map(|k| i + k).unwrap_or(bytes.len());
                let body = std::str::from_utf8(&bytes[i + 1..end]).unwrap();
                if body.is_empty() {
                    p.ops.push(Op { kind: OpKind::PrintCell, arg: -1, arg2: 1, arg3: 0 });
                } else {
                    let v = VarRef::dec(body);
                    p.ops.push(Op { kind: OpKind::PrintCell, arg: v.addr as i32, arg2: v.w as i32, arg3: 0 });
                }
                i = end;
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
                            out.push(Op { kind: OpKind::MulAdd, arg: o, arg2: d, arg3: 0 });
                        }
                    }
                    out.push(Op { kind: OpKind::Clear, arg: 0, arg2: 0, arg3: 0 });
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

/// Expression Rust (de type u32) qui lit la valeur d'une variable : 1, 2 ou 4 octets, poids faible d'abord
fn rd(v: VarRef) -> String {
    let a = v.addr;
    match v.w {
        1 => format!("(tape[{}] as u32)", a),
        2 => format!("(tape[{}] as u32 | (tape[{}] as u32) << 8)", a, a + 1),
        _ => format!(
            "(tape[{}] as u32 | (tape[{}] as u32) << 8 | (tape[{}] as u32) << 16 | (tape[{}] as u32) << 24)",
            a,
            a + 1,
            a + 2,
            a + 3
        ),
    }
}

/// Instruction Rust qui écrit une expression u32 dans une variable (coupée à la largeur de la variable)
fn wr(v: VarRef, expr: &str) -> String {
    let a = v.addr;
    match v.w {
        1 => format!("tape[{}] = ({}) as u8;", a, expr),
        2 => format!("{{ let v = {}; tape[{}] = v as u8; tape[{}] = (v >> 8) as u8; }}", expr, a, a + 1),
        _ => format!(
            "{{ let v = {}; tape[{}] = v as u8; tape[{}] = (v >> 8) as u8; tape[{}] = (v >> 16) as u8; tape[{}] = (v >> 24) as u8; }}",
            expr,
            a,
            a + 1,
            a + 2,
            a + 3
        ),
    }
}

/// Un calcul sur des octets seulement s'écrit en Rust « simple » (u8), comme avant les grands nombres
fn calc_is_byte(c: &Calc) -> bool {
    c.op != '<'
        && c.op != '>'
        && c.src.w == 1
        && c.dst.w == 1
        && match c.rhs {
            Rhs::Cell(v) => v.w == 1,
            Rhs::Num(n) => c.op == '+' || c.op == '-' || c.op == '*' || n <= 255,
        }
}

/// Idem pour une condition
fn cond_is_byte(c: &Cond) -> bool {
    c.src.w == 1
        && match c.rhs {
            Rhs::Cell(v) => v.w == 1,
            Rhs::Num(n) => n <= 255,
        }
}

/// Le symbole d'une comparaison
fn cmp_sym(cmp: char) -> &'static str {
    match cmp {
        'e' => "==",
        'n' => "!=",
        'l' => "<",
        'g' => ">",
        'L' => "<=",
        _ => ">=",
    }
}

/// Un morceau de texte, en Rust : une expression de type &[u8]
fn part_rust(part: &Part) -> String {
    match part {
        Part::Lit(t) => format!("&b\"{}\"[..]", t.as_bytes().escape_ascii()),
        Part::Var(v) => format!("t_get(&tape[..], {}, {})", v.addr, v.cap),
    }
}

/// La condition d'un "si" ou d'un "tantque", en Rust
fn cond_rust(c: &Cond) -> String {
    let sym = cmp_sym(c.cmp);
    if cond_is_byte(c) {
        let rhs = match c.rhs {
            Rhs::Cell(v) => format!("tape[{}]", v.addr),
            Rhs::Num(n) => format!("{}u8", n),
        };
        format!("tape[{}] {} {}", c.src.addr, sym, rhs)
    } else {
        let rhs = match c.rhs {
            Rhs::Cell(v) => rd(v),
            Rhs::Num(n) => format!("{}u32", n),
        };
        format!("{} {} {}", rd(c.src), sym, rhs)
    }
}

/// Écrit le code Rust d'une suite d'opérations (le programme principal ou le corps d'une fonction).
/// in_fn : vrai si on est dans le corps d'une fonction (les variables tape, out... y sont des références).
fn gen_ops(p: &Program, ops: &[Op], out: &mut impl Write, uses_input: bool, in_fn: bool) -> io::Result<()> {
    for op in ops {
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
                        let back = (-op.arg) as usize % TAPE_SIZE;
                        writeln!(
                            out,
                        "    ptr = (ptr + {} - {}) % {};",
                        TAPE_SIZE, back, TAPE_SIZE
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
                writeln!(out, "    out.write_all(b\"{}\").unwrap();", text.as_bytes().escape_ascii())?;
            }

            OpKind::Goto => {
                writeln!(out, "    ptr = {};", op.arg)?;
            }

            OpKind::Calc => {
                let c = p.calcs[op.arg as usize];
                if calc_is_byte(&c) {
                    // octets seulement : du Rust simple en u8
                    let rhs = match c.rhs {
                        Rhs::Cell(v) => format!("tape[{}]", v.addr),
                        Rhs::Num(n) if c.op == '/' || c.op == '%' => format!("{}u8", n),
                        Rhs::Num(n) => format!("{}u8", n % 256),
                    };
                    let (d, sr) = (c.dst.addr, c.src.addr);
                    match c.op {
                        '+' => writeln!(out, "    tape[{}] = tape[{}].wrapping_add({});", d, sr, rhs)?,
                        '-' => writeln!(out, "    tape[{}] = tape[{}].wrapping_sub({});", d, sr, rhs)?,
                        '*' => writeln!(out, "    tape[{}] = tape[{}].wrapping_mul({});", d, sr, rhs)?,
                        '&' | '|' | '^' => writeln!(out, "    tape[{}] = tape[{}] {} {};", d, sr, c.op, rhs)?,
                        _ => {
                            // / et % : on refuse proprement la division par zéro à l'exécution
                            if let Rhs::Cell(_) = c.rhs {
                                writeln!(
                                    out,
                                    "    {{ let d = {}; if d == 0 {{ out.flush().unwrap(); eprintln!(\"Erreur d'exécution : division par zéro\"); std::process::exit(1); }} tape[{}] = tape[{}] {} d; }}",
                                    rhs, d, sr, c.op
                                )?;
                            } else {
                                writeln!(out, "    tape[{}] = tape[{}] {} {};", d, sr, c.op, rhs)?;
                            }
                        }
                    }
                } else {
                    // au moins un nombre de plusieurs octets : calcul en u32, résultat coupé à la largeur de la destination
                    let l = rd(c.src);
                    let r = match c.rhs {
                        Rhs::Cell(v) => rd(v),
                        Rhs::Num(n) => format!("{}u32", n),
                    };
                    match c.op {
                        '+' | '-' | '*' => {
                            let m = match c.op {
                                '+' => "wrapping_add",
                                '-' => "wrapping_sub",
                                _ => "wrapping_mul",
                            };
                            writeln!(out, "    {}", wr(c.dst, &format!("{}.{}({})", l, m, r)))?;
                        }
                        '&' | '|' | '^' => {
                            writeln!(out, "    {}", wr(c.dst, &format!("{} {} {}", l, c.op, r)))?;
                        }
                        '<' | '>' => {
                            // un décalage de 32 bits ou plus donne 0
                            let m = if c.op == '<' { "checked_shl" } else { "checked_shr" };
                            writeln!(out, "    {}", wr(c.dst, &format!("{}.{}({}).unwrap_or(0)", l, m, r)))?;
                        }
                        _ => {
                            if let Rhs::Cell(_) = c.rhs {
                                writeln!(
                                    out,
                                    "    {{ let d = {}; if d == 0 {{ out.flush().unwrap(); eprintln!(\"Erreur d'exécution : division par zéro\"); std::process::exit(1); }} {} }}",
                                    r,
                                    wr(c.dst, &format!("{} {} d", l, c.op))
                                )?;
                            } else {
                                writeln!(out, "    {}", wr(c.dst, &format!("{} {} {}", l, c.op, r)))?;
                            }
                        }
                    }
                }
            }

            OpKind::If => {
                let c = p.conds[op.arg as usize];
                writeln!(out, "    if {} {{", cond_rust(&c))?;
            }
            OpKind::While => {
                let c = p.conds[op.arg as usize];
                writeln!(out, "    while {} {{", cond_rust(&c))?;
            }
            OpKind::Else => {
                writeln!(out, "    }} else {{")?;
            }
            OpKind::EndIf => {
                writeln!(out, "    }}")?;
            }

            OpKind::Copy => {
                let (sw, dw) = ((op.arg3 / 16) as u8, (op.arg3 % 16) as u8);
                if sw == 1 && dw == 1 {
                    if op.arg != op.arg2 {
                        writeln!(out, "    tape[{}] = tape[{}];", op.arg2, op.arg)?;
                    }
                } else if !(op.arg == op.arg2 && sw == dw) {
                    let src = VarRef { addr: op.arg as usize, w: sw };
                    let dst = VarRef { addr: op.arg2 as usize, w: dw };
                    writeln!(out, "    {}", wr(dst, &rd(src)))?;
                }
            }

            OpKind::Mem => {
                let m = p.mems[op.arg as usize];
                if matches!(m.kind, 'P' | 'Q' | 'O') {
                    let fail = |msg: &str| {
                        format!("{{ out.flush().unwrap(); eprintln!(\"Erreur d'exécution : {}\"); std::process::exit(1); }}", msg)
                    };
                    match m.kind {
                        'P' => writeln!(out, "    unsafe {{ if SP >= STK_N {} STK[SP] = {}; SP += 1; }}", fail("pile pleine"), rd(m.var))?,
                        'Q' => writeln!(out, "    unsafe {{ if SP >= STK_N {} STK[SP] = {}u32; SP += 1; }}", fail("pile pleine"), m.value)?,
                        _ => writeln!(out, "    unsafe {{ if SP == 0 {} SP -= 1; let v = STK[SP]; {} }}", fail("pile vide"), wr(m.var, "v"))?,
                    }
                    continue;
                }
                if m.addr.is_machine() {
                    let a = match m.addr {
                        Addr::MachineVar(v) | Addr::Var(v) => rd(v),
                        Addr::MachineConst(c) | Addr::Const(c) => format!("{}u32", c),
                    };
                    match m.kind {
                        'L' => writeln!(out, "    {{ let v = m_read({}, {}); {} }}", a, m.var.w, wr(m.var, "v"))?,
                        'S' => writeln!(out, "    m_write({}, {}, {});", a, m.var.w, rd(m.var))?,
                        _ => writeln!(out, "    m_write({}, 1, {}u32);", a, m.value)?,
                    }
                    continue;
                }
                // l'adresse : le contenu d'une variable (ramené dans la bande) ou un nombre fixe
                let addr = match m.addr {
                    Addr::Var(v) => format!("({} as usize) % {}", rd(v), TAPE_SIZE),
                    Addr::Const(c) => format!("{}usize", c),
                    _ => unreachable!(),
                };
                // la case n° k après l'adresse a (la bande est circulaire)
                let cell = |k: u8| -> String {
                    if k == 0 {
                        "a".to_string()
                    } else {
                        format!("(a + {}) % {}", k, TAPE_SIZE)
                    }
                };
                match m.kind {
                    'L' => {
                        if m.var.w == 1 {
                            writeln!(out, "    {{ let a = {}; tape[{}] = tape[a]; }}", addr, m.var.addr)?;
                        } else {
                            let parts: Vec<String> =
                                (0..m.var.w).map(|k| format!("(tape[{}] as u32) << {}", cell(k), 8 * k as u32)).collect();
                            writeln!(out, "    {{ let a = {}; {} }}", addr, wr(m.var, &parts.join(" | ")))?;
                        }
                    }
                    'S' => {
                        if m.var.w == 1 {
                            writeln!(out, "    {{ let a = {}; tape[a] = tape[{}]; }}", addr, m.var.addr)?;
                        } else {
                            let stores: Vec<String> =
                                (0..m.var.w).map(|k| format!("tape[{}] = (v >> {}) as u8;", cell(k), 8 * k as u32)).collect();
                            writeln!(out, "    {{ let a = {}; let v = {}; {} }}", addr, rd(m.var), stores.join(" "))?;
                        }
                    }
                    _ => {
                        writeln!(out, "    {{ let a = {}; tape[a] = {}u8; }}", addr, m.value % 256)?;
                    }
                }
            }

            OpKind::Text => match &p.texts[op.arg as usize] {
                TextOp::Set(parts, dst) => {
                    let list: Vec<String> = parts.iter().map(part_rust).collect();
                    if p.os {
                        writeln!(out, "    {{ let t = t_join(&[{}]); t_set(&mut tape[..], {}, {}, t); }}", list.join(", "), dst.addr, dst.cap)?;
                    } else {
                        writeln!(out, "    {{ let t = [{}].concat(); t_set(&mut tape[..], {}, {}, &t); }}", list.join(", "), dst.addr, dst.cap)?;
                    }
                }
                TextOp::Print(v) => {
                    writeln!(out, "    out.write_all({}).unwrap();", part_rust(&Part::Var(*v)))?;
                }
                TextOp::Read(v) => {
                    writeln!(out, "    {{")?;
                    writeln!(out, "        out.flush().unwrap();")?;
                    writeln!(out, "        let mut line: Vec<u8> = Vec::new();")?;
                    writeln!(out, "        stdin_lock.read_until(b'\\n', &mut line).unwrap_or(0);")?;
                    writeln!(out, "        while matches!(line.last(), Some(b'\\n') | Some(b'\\r')) {{ line.pop(); }}")?;
                    writeln!(out, "        t_set(&mut tape[..], {}, {}, &line);", v.addr, v.cap)?;
                    writeln!(out, "    }}")?;
                }
                TextOp::If(src, cmp, rhs) | TextOp::While(src, cmp, rhs) => {
                    let word = if let TextOp::If(..) = &p.texts[op.arg as usize] { "if" } else { "while" };
                    writeln!(out, "    {} {} {} {} {{", word, part_rust(&Part::Var(*src)), cmp_sym(*cmp), part_rust(rhs))?;
                }
            },

            OpKind::SetVar => {
                let dst = VarRef { addr: op.arg as usize, w: op.arg2 as u8 };
                let value = op.arg3 as u32;
                if dst.w == 1 {
                    writeln!(out, "    tape[{}] = {}u8;", dst.addr, value % 256)?;
                } else {
                    writeln!(out, "    {}", wr(dst, &format!("{}u32", value)))?;
                }
            }

            OpKind::PrintCell => {
                if op.arg < 0 {
                    writeln!(out, "    write!(out, \"{{}}\", tape[ptr]).unwrap();")?;
                } else if op.arg2 <= 1 {
                    writeln!(out, "    write!(out, \"{{}}\", tape[{}]).unwrap();", op.arg)?;
                } else {
                    let v = VarRef { addr: op.arg as usize, w: op.arg2 as u8 };
                    writeln!(out, "    write!(out, \"{{}}\", {}).unwrap();", rd(v))?;
                }
            }

            OpKind::Call if op.arg2 > 0 => {
                // on garde nos paramètres de côté, on met les nouveaux, on appelle, puis on reprend les nôtres
                let (start, tmp, len) = p.self_calls[op.arg2 as usize - 1];
                writeln!(out, "    {{ let mut keep = [0u8; {}]; keep.copy_from_slice(&tape[{}..{}]);", len, start, start + len)?;
                writeln!(out, "      tape.copy_within({}..{}, {});", tmp, tmp + len, start)?;
                writeln!(out, "      f{}(tape, &mut ptr, out{});", op.arg, if uses_input { ", stdin_lock" } else { "" })?;
                writeln!(out, "      tape[{}..{}].copy_from_slice(&keep); }}", start, start + len)?;
            }

            OpKind::Call => {
                if in_fn {
                    writeln!(out, "    f{}(tape, &mut ptr, out{});", op.arg, if uses_input { ", stdin_lock" } else { "" })?;
                } else {
                    writeln!(
                        out,
                        "    f{}(&mut tape, &mut ptr, &mut out{});",
                        op.arg,
                        if uses_input { ", &mut stdin_lock" } else { "" }
                    )?;
                }
            }

            OpKind::FnStart | OpKind::FnEnd => {}
        }
    }
    Ok(())
}

/* ── Génération du code Rust ──
   Jz/Jnz sont toujours parfaitement imbriqués (garanti par check_brackets
   + la pile loop_stack), donc on peut les traduire directement en
   `while tape[ptr] != 0 { ... }` sans avoir besoin de goto/labels. */

/// Début du programme généré avec --os : démarrage du processeur et affichage, sans Linux
const OS_PRELUDE: &str = r###"#![no_std]
#![no_main]
// memcpy, memset... : Rust prévient quand un programme les définit lui-même. Ici c'est voulu, il n'y a pas de Linux pour les fournir.
#![allow(unused_macros, unused_imports, suspicious_runtime_symbol_definitions)]
use core::arch::{asm, global_asm};
use core::fmt::Write;

// ── Démarrage ──
// Le chargeur (QEMU ou GRUB) lit l'en-tête multiboot, place le programme à l'adresse 1 Mo et saute à _start.
// Le processeur est alors en mode 32 bits : on prépare la mémoire, puis on passe en mode 64 bits.
global_asm!(r#"
.section .multiboot, "a"
.align 4
mb_header:
    .long 0x1BADB002
    .long 0x00010003
    .long -(0x1BADB002 + 0x00010003)
    .long mb_header
    .long __load_start
    .long __load_end
    .long __bss_end
    .long _start

.section .boot, "ax"
.code32
.globl _start
_start:
    cli
    cld
    movl $stack_top, %esp

    // tables de pages : les 4 premiers Go, adresse virtuelle = adresse physique, par pages de 2 Mo
    movl $page_p3 + 3, page_p4
    movl $page_p2 + 0x0003, page_p3
    movl $page_p2 + 0x1003, page_p3 + 8
    movl $page_p2 + 0x2003, page_p3 + 16
    movl $page_p2 + 0x3003, page_p3 + 24
    movl $page_p2, %edi
    movl $0x83, %eax
    movl $2048, %ecx
1:  movl %eax, (%edi)
    addl $0x200000, %eax
    addl $8, %edi
    decl %ecx
    jnz 1b

    movl $page_p4, %eax
    movl %eax, %cr3
    movl %cr4, %eax
    orl $0x620, %eax            // PAE, et instructions SSE autorisées
    movl %eax, %cr4
    movl $0xC0000080, %ecx      // registre EFER : mode long
    rdmsr
    orl $0x100, %eax
    wrmsr
    movl %cr0, %eax
    andl $0xFFFFFFFB, %eax      // calculs SSE par le processeur
    orl $0x80000002, %eax       // pagination activée
    movl %eax, %cr0
    lgdt gdt_ptr
    pushl $8
    pushl $start64
    lretl

.code64
start64:
    movw $16, %ax
    movw %ax, %ds
    movw %ax, %es
    movw %ax, %ss
    movw %ax, %fs
    movw %ax, %gs
    movq $stack_top, %rsp
    xorl %ebp, %ebp
    call bf_main
2:  hlt
    jmp 2b

.section .rodata
.align 8
gdt:
    .quad 0
    .quad 0x00AF9A000000FFFF
    .quad 0x00CF92000000FFFF
gdt_ptr:
    .word . - gdt - 1
    .long gdt

.section .bss
.align 4096
page_p4: .skip 4096
page_p3: .skip 4096
page_p2: .skip 16384
.align 16
stack_bottom: .skip 16777216
stack_top:
"#, options(att_syntax));

// ── Fonctions de base que Linux fournit d'habitude ──
#[no_mangle]
pub unsafe extern "C" fn memcpy(d: *mut u8, s: *const u8, n: usize) -> *mut u8 {
    asm!("rep movsb", inout("rdi") d => _, inout("rsi") s => _, inout("rcx") n => _, options(nostack, preserves_flags));
    d
}
#[no_mangle]
pub unsafe extern "C" fn memmove(d: *mut u8, s: *const u8, n: usize) -> *mut u8 {
    if (d as usize) <= (s as usize) || (d as usize) >= (s as usize) + n {
        return memcpy(d, s, n);
    }
    asm!("std", "rep movsb", "cld", inout("rdi") d.add(n - 1) => _, inout("rsi") s.add(n - 1) => _, inout("rcx") n => _, options(nostack));
    d
}
#[no_mangle]
pub unsafe extern "C" fn memset(d: *mut u8, c: i32, n: usize) -> *mut u8 {
    asm!("rep stosb", inout("rdi") d => _, in("al") c as u8, inout("rcx") n => _, options(nostack, preserves_flags));
    d
}
#[no_mangle]
pub unsafe extern "C" fn memcmp(a: *const u8, b: *const u8, n: usize) -> i32 {
    let mut i = 0;
    while i < n {
        let (x, y) = (*a.add(i), *b.add(i));
        if x != y {
            return x as i32 - y as i32;
        }
        i += 1;
    }
    0
}
#[no_mangle]
pub unsafe extern "C" fn bcmp(a: *const u8, b: *const u8, n: usize) -> i32 {
    memcmp(a, b, n)
}

unsafe fn outb(port: u16, v: u8) {
    asm!("out dx, al", in("dx") port, in("al") v, options(nomem, nostack, preserves_flags));
}
unsafe fn inb(port: u16) -> u8 {
    let v: u8;
    asm!("in al, dx", in("dx") port, out("al") v, options(nomem, nostack, preserves_flags));
    v
}

// M[adr] : lit ou écrit à une vraie adresse de la machine, sur 1, 2 ou 4 octets.
// En assembleur, pour que Rust ne supprime ni ne regroupe jamais ces accès : le matériel les voit tous.
fn m_read(a: u32, w: u8) -> u32 {
    let a = a as usize;
    let v: u32;
    unsafe {
        match w {
            1 => asm!("movzx {0:e}, byte ptr [{1}]", out(reg) v, in(reg) a, options(nostack, preserves_flags)),
            2 => asm!("movzx {0:e}, word ptr [{1}]", out(reg) v, in(reg) a, options(nostack, preserves_flags)),
            _ => asm!("mov {0:e}, dword ptr [{1}]", out(reg) v, in(reg) a, options(nostack, preserves_flags)),
        }
    }
    v
}
fn m_write(a: u32, w: u8, v: u32) {
    let a = a as usize;
    unsafe {
        match w {
            1 => asm!("mov byte ptr [{0}], {1}", in(reg) a, in(reg_byte) v as u8, options(nostack, preserves_flags)),
            2 => asm!("mov word ptr [{0}], {1:x}", in(reg) a, in(reg) v, options(nostack, preserves_flags)),
            _ => asm!("mov dword ptr [{0}], {1:e}", in(reg) a, in(reg) v, options(nostack, preserves_flags)),
        }
    }
}

/// Fin du programme : le processeur se met en sommeil
fn halt() -> ! {
    loop {
        unsafe { asm!("cli", "hlt", options(nomem, nostack)) }
    }
}

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    let _ = Screen.write_all(b"\nErreur interne : programme arrete\n");
    halt()
}

// ── L'écran : 80 x 25 caractères, rangés en mémoire à partir de l'adresse 0xB8000 ──
// Chaque caractère occupe 2 octets : le code du caractère, puis sa couleur.
// Tout est aussi envoyé sur le port série (option -serial stdio de QEMU).
const VGA: *mut u16 = 0xB8000 as *mut u16;
const COLOR: u16 = 0x0700; // gris clair sur noir
static mut POS: usize = 0; // position du curseur, de 0 à 1999
static mut UTF_LEFT: u8 = 0; // octets encore attendus pour finir une lettre accentuée
static mut UTF_CODE: u32 = 0;

struct Screen;

impl Screen {
    fn init(&mut self) {
        unsafe {
            for i in 0..2000 {
                VGA.add(i).write_volatile(COLOR | 32);
            }
            // port série : 115200 bauds, 8 bits
            outb(0x3F9, 0);
            outb(0x3FB, 0x80);
            outb(0x3F8, 1);
            outb(0x3F9, 0);
            outb(0x3FB, 3);
            outb(0x3FA, 0xC7);
            self.cursor();
        }
    }

    unsafe fn cursor(&mut self) {
        outb(0x3D4, 14);
        outb(0x3D5, (POS >> 8) as u8);
        outb(0x3D4, 15);
        outb(0x3D5, POS as u8);
    }

    unsafe fn serial(&mut self, b: u8) {
        let mut tries = 0;
        while inb(0x3FD) & 0x20 == 0 && tries < 100_000 {
            tries += 1;
        }
        outb(0x3F8, b);
    }

    /// Place un caractère (déjà traduit pour la carte graphique) et fait défiler l'écran si besoin
    unsafe fn put(&mut self, b: u8) {
        match b {
            b'\n' => POS = (POS / 80 + 1) * 80,
            b'\r' => POS = POS / 80 * 80,
            b'\t' => POS = (POS / 8 + 1) * 8,
            8 => POS = POS.saturating_sub(1),
            12 => {
                // caractère 12 : efface l'écran et revient en haut à gauche
                for i in 0..2000 {
                    VGA.add(i).write_volatile(COLOR | 32);
                }
                POS = 0;
            }
            _ => {
                VGA.add(POS).write_volatile(COLOR | b as u16);
                POS += 1;
            }
        }
        if POS >= 2000 {
            for i in 0..1920 {
                VGA.add(i).write_volatile(VGA.add(i + 80).read_volatile());
            }
            for i in 1920..2000 {
                VGA.add(i).write_volatile(COLOR | 32);
            }
            POS -= 80;
        }
    }

    /// Les lettres accentuées arrivent en UTF-8 (2 octets ou plus) : on les traduit pour la carte graphique
    unsafe fn byte(&mut self, b: u8) {
        if UTF_LEFT > 0 && b & 0xC0 == 0x80 {
            UTF_CODE = UTF_CODE << 6 | (b & 0x3F) as u32;
            UTF_LEFT -= 1;
            if UTF_LEFT == 0 {
                self.put(to_cp437(UTF_CODE));
            }
            return;
        }
        UTF_LEFT = 0;
        match b {
            0xC2..=0xDF => {
                UTF_LEFT = 1;
                UTF_CODE = (b & 0x1F) as u32;
            }
            0xE0..=0xEF => {
                UTF_LEFT = 2;
                UTF_CODE = (b & 0x0F) as u32;
            }
            0xF0..=0xF4 => {
                UTF_LEFT = 3;
                UTF_CODE = (b & 0x07) as u32;
            }
            _ => self.put(b),
        }
    }

    fn write_all(&mut self, t: &[u8]) -> Result<(), ()> {
        unsafe {
            for &b in t {
                if b == b'\n' {
                    self.serial(b'\r');
                }
                if b == 12 {
                    for &e in b"\x1b[2J\x1b[H" {
                        self.serial(e); // la même demande, pour un terminal (-nographic)
                    }
                } else {
                    self.serial(b);
                }
                self.byte(b);
            }
            self.cursor();
        }
        Ok(())
    }

    fn flush(&mut self) -> Result<(), ()> {
        Ok(())
    }
}

impl core::fmt::Write for Screen {
    fn write_str(&mut self, s: &str) -> core::fmt::Result {
        let _ = self.write_all(s.as_bytes());
        Ok(())
    }
}

fn to_cp437(code: u32) -> u8 {
    match char::from_u32(code).unwrap_or('?') {
        'Ç' => 0x80, 'ü' => 0x81, 'é' => 0x82, 'â' => 0x83, 'ä' => 0x84, 'à' => 0x85, 'ç' => 0x87,
        'ê' => 0x88, 'ë' => 0x89, 'è' => 0x8A, 'ï' => 0x8B, 'î' => 0x8C, 'É' => 0x90, 'ô' => 0x93,
        'ö' => 0x94, 'û' => 0x96, 'ù' => 0x97, 'ñ' => 0xA4, '«' => 0xAE, '»' => 0xAF, '°' => 0xF8,
        'À' | 'Â' => b'A', 'È' | 'Ê' | 'Ë' => b'E', 'Î' | 'Ï' => b'I', 'Ô' => b'O', 'Ù' | 'Û' => b'U',
        'Ä' => 0x8E, 'Ö' => 0x99, 'Ü' => 0x9A, 'ÿ' => 0x98, '²' => 0xFD, '£' => 0x9C, 'µ' => 0xE6, '§' => 0x15,
        '¨' => b'"', '’' | '‘' => b'\'', '\u{A0}' => b' ',
        _ => b'?',
    }
}

// ── Le clavier ──
// Il n'envoie pas des lettres mais des numéros de touches, lus sur le port 0x60. On les traduit ici
// pour un clavier AZERTY français. Une touche relâchée envoie le même numéro + 128.
// Les caractères reçus par le port série (option -nographic de QEMU) sont acceptés aussi.
static mut SHIFT: bool = false;
static mut ALTGR: bool = false;
static mut CTRL: bool = false;
static mut CAPS: bool = false;
static mut EXT: bool = false; // le numéro précédent était 0xE0 : touche « étendue »
static mut DEAD: char = '\0'; // ^ ou ¨ déjà tapé, en attente de sa voyelle

const LINE_MAX: usize = 1024;
static mut LINE: [u8; LINE_MAX] = [0; LINE_MAX]; // la ligne en cours de lecture
static mut LINE_LEN: usize = 0;
static mut LINE_POS: usize = 0; // prochain caractère à donner au programme

/// Les touches de la rangée des chiffres : normale, avec Maj, avec AltGr
const ROW: [(char, char, char); 12] = [
    ('&', '1', '\0'), ('é', '2', '~'), ('"', '3', '#'), ('\'', '4', '{'), ('(', '5', '['), ('-', '6', '|'),
    ('è', '7', '`'), ('_', '8', '\\'), ('ç', '9', '^'), ('à', '0', '@'), (')', '°', ']'), ('=', '+', '}'),
];

fn azerty(code: u8, shift: bool, altgr: bool, caps: bool) -> char {
    if code >= 0x02 && code <= 0x0D {
        let (normal, maj, gr) = ROW[code as usize - 2];
        if altgr {
            return gr;
        }
        if caps && !shift {
            match normal {
                'é' => return 'É',
                'è' => return 'È',
                'ç' => return 'Ç',
                'à' => return 'À',
                _ => {}
            }
        }
        return if shift { maj } else { normal };
    }
    let letter = match code {
        0x10..=0x19 => b"azertyuiop"[code as usize - 0x10],
        0x1E..=0x27 => b"qsdfghjklm"[code as usize - 0x1E],
        0x2C..=0x31 => b"wxcvbn"[code as usize - 0x2C],
        _ => 0,
    };
    if letter != 0 {
        if altgr {
            return if letter == b'e' { '€' } else { '\0' };
        }
        return if shift != caps { letter.to_ascii_uppercase() as char } else { letter as char };
    }
    if altgr {
        return '\0';
    }
    let (normal, maj) = match code {
        0x29 => ('²', '²'),
        0x1A => ('^', '¨'),
        0x1B => ('$', '£'),
        0x28 => ('ù', '%'),
        0x2B => ('*', 'µ'),
        0x56 => ('<', '>'),
        0x32 => (',', '?'),
        0x33 => (';', '.'),
        0x34 => (':', '/'),
        0x35 => ('!', '§'),
        0x39 | 0x0F => (' ', ' '),
        0x1C => ('\n', '\n'),
        0x0E => ('\x08', '\x08'),
        // pavé numérique
        0x47..=0x53 => {
            let c = b"789-456+1230."[code as usize - 0x47] as char;
            (c, c)
        }
        0x37 => ('*', '*'),
        _ => ('\0', '\0'),
    };
    if shift { maj } else { normal }
}

/// ^ puis e donne ê, ¨ puis i donne ï...
fn accent(dead: char, c: char) -> char {
    let (from, to) = if dead == '^' { ("aeiouAEIOU ", "âêîôûÂÊÎÔÛ^") } else { ("aeiouyAEIOU ", "äëïöüÿÄËÏÖÜ¨") };
    match from.chars().position(|x| x == c) {
        Some(n) => to.chars().nth(n).unwrap_or('\0'),
        None => '\0',
    }
}

struct Keyboard;

impl Keyboard {
    /// Attend une touche et renvoie son caractère (Ctrl+D donne le code 4)
    unsafe fn key(&mut self) -> char {
        loop {
            let status = inb(0x64);
            if status != 0xFF && status & 1 != 0 {
                let code = inb(0x60);
                if status & 0x20 != 0 {
                    continue; // c'est la souris
                }
                if code == 0xE0 {
                    EXT = true;
                    continue;
                }
                let ext = EXT;
                EXT = false;
                let down = code < 0x80;
                match (code & 0x7F, ext) {
                    (0x2A, false) | (0x36, false) => SHIFT = down,
                    (0x38, true) => ALTGR = down,
                    (0x1D, _) => CTRL = down,
                    (0x3A, false) if down => CAPS = !CAPS,
                    (k, _) if down => {
                        let c = match (k, ext) {
                            (0x35, true) => '/',
                            (0x1C, true) => '\n',
                            (_, true) => '\0', // flèches, Suppr... : pas de caractère
                            _ => azerty(k, SHIFT, ALTGR, CAPS),
                        };
                        if CTRL && !ALTGR {
                            if c == 'd' || c == 'D' {
                                return '\x04';
                            }
                            continue;
                        }
                        if c == '\0' {
                            continue;
                        }
                        if DEAD != '\0' {
                            let r = accent(DEAD, c);
                            DEAD = '\0';
                            return if r != '\0' { r } else { c };
                        }
                        if k == 0x1A && !ext {
                            DEAD = c;
                            continue;
                        }
                        return c;
                    }
                    _ => {}
                }
                continue;
            }
            let serial = inb(0x3FD);
            if serial != 0xFF && serial & 1 != 0 {
                if let Some(c) = self.serial_char() {
                    return c;
                }
            }
            core::hint::spin_loop();
        }
    }

    unsafe fn serial_byte(&mut self) -> u8 {
        while inb(0x3FD) & 1 == 0 {
            core::hint::spin_loop();
        }
        inb(0x3F8)
    }

    /// Un caractère du port série (de 1 à 4 octets en UTF-8)
    unsafe fn serial_char(&mut self) -> Option<char> {
        let b = self.serial_byte();
        let (left, start) = match b {
            b'\r' => return Some('\n'),
            0x7F => return Some('\x08'),
            b'\n' | 4 | 8 | 32..=0x7E => return Some(b as char),
            0xC2..=0xDF => (1, b & 0x1F),
            0xE0..=0xEF => (2, b & 0x0F),
            0xF0..=0xF4 => (3, b & 0x07),
            _ => return None,
        };
        let mut code = start as u32;
        for _ in 0..left {
            code = code << 6 | (self.serial_byte() & 0x3F) as u32;
        }
        char::from_u32(code)
    }

    /// Lit une ligne entière : affiche ce qui est tapé et gère la touche Effacement
    unsafe fn fill(&mut self) {
        LINE_LEN = 0;
        LINE_POS = 0;
        loop {
            match self.key() {
                '\n' => {
                    LINE[LINE_LEN] = b'\n';
                    LINE_LEN += 1;
                    let _ = Screen.write_all(b"\n");
                    return;
                }
                '\x04' => {
                    // Ctrl+D : fin de la saisie, seulement en début de ligne
                    if LINE_LEN == 0 {
                        return;
                    }
                }
                '\x08' => {
                    if LINE_LEN > 0 {
                        LINE_LEN -= 1;
                        // une lettre accentuée occupe plusieurs octets : on les enlève tous
                        while LINE_LEN > 0 && LINE[LINE_LEN] & 0xC0 == 0x80 {
                            LINE_LEN -= 1;
                        }
                        let _ = Screen.write_all(b"\x08 \x08");
                    }
                }
                c => {
                    let mut buf = [0u8; 4];
                    let bytes = c.encode_utf8(&mut buf).as_bytes();
                    if LINE_LEN + bytes.len() < LINE_MAX {
                        for &b in bytes {
                            LINE[LINE_LEN] = b;
                            LINE_LEN += 1;
                        }
                        let _ = Screen.write_all(bytes);
                    }
                }
            }
        }
    }

    /// Un seul octet, pour l'instruction ','
    fn read(&mut self, buf: &mut [u8; 1]) -> Result<usize, ()> {
        unsafe {
            if LINE_POS >= LINE_LEN {
                self.fill();
            }
            if LINE_POS >= LINE_LEN {
                return Ok(0);
            }
            buf[0] = LINE[LINE_POS];
            LINE_POS += 1;
        }
        Ok(1)
    }

    /// Une ligne, pour '@' et '@nom'
    fn read_until(&mut self, end: u8, line: &mut Vec<u8>) -> Result<usize, ()> {
        let mut b = [0u8; 1];
        while self.read(&mut b)? > 0 {
            line.buf[line.n] = b[0];
            line.n += 1;
            if b[0] == end || line.n == LINE_MAX {
                break;
            }
        }
        Ok(line.n)
    }
}

/// Une liste d'octets de taille limitée (le vrai Vec de Rust a besoin d'un système)
struct Vec<T> {
    buf: [T; LINE_MAX],
    n: usize,
}

impl Vec<u8> {
    fn new() -> Self {
        Vec { buf: [0; LINE_MAX], n: 0 }
    }
    fn pop(&mut self) {
        self.n -= 1;
    }
}

impl core::ops::Deref for Vec<u8> {
    type Target = [u8];
    fn deref(&self) -> &[u8] {
        &self.buf[..self.n]
    }
}

impl IntoIterator for Vec<u8> {
    type Item = u8;
    type IntoIter = core::iter::Take<core::array::IntoIter<u8, LINE_MAX>>;
    fn into_iter(self) -> Self::IntoIter {
        IntoIterator::into_iter(self.buf).take(self.n)
    }
}

macro_rules! eprintln {
    ($($t:tt)*) => {{ let _ = write!(Screen, $($t)*); let _ = Screen.write_all(b"\n"); }};
}

mod std {
    pub mod process {
        pub fn exit(_: i32) -> ! {
            crate::halt()
        }
    }
}

// Met bout à bout plusieurs textes dans une zone de travail
static mut JOIN: [u8; 30000] = [0; 30000];
fn t_join(parts: &[&[u8]]) -> &'static [u8] {
    unsafe {
        let mut n = 0;
        for p in parts {
            for &b in p.iter() {
                if n < 30000 {
                    JOIN[n] = b;
                    n += 1;
                }
            }
        }
        &JOIN[..n]
    }
}

"###;

/// Plan de la mémoire du programme généré avec --os (pour l'éditeur de liens)
const OS_LINK: &str = r#"ENTRY(_start)
PROVIDE(rust_eh_personality = 0);
PHDRS { all PT_LOAD FLAGS(7); }
SECTIONS {
  . = 1M;
  __load_start = .;
  .multiboot : { KEEP(*(.multiboot)) } :all
  .text : { KEEP(*(.boot)) *(.text .text.*) } :all
  .rodata : ALIGN(16) { *(.rodata .rodata.*) } :all
  .data : ALIGN(16) { *(.data .data.*) *(.got .got.*) } :all
  __load_end = .;
  .bss : ALIGN(4096) { *(.bss .bss.*) *(COMMON) } :all
  __bss_end = .;
  /DISCARD/ : { *(.eh_frame*) *(.gcc_except_table*) *(.note*) *(.comment*) }
}
"#;

/// Fonctions ajoutées au programme généré quand il utilise des variables de texte
const TEXT_HELPERS: &str = r#"// Le texte rangé à partir de la case a (cap octets au maximum), sans son 0 final
fn t_get(tape: &[u8], a: usize, cap: usize) -> &[u8] {
    let t = &tape[a..a + cap];
    let n = t.iter().position(|&b| b == 0).unwrap_or(cap);
    &t[..n]
}

// Range un texte à partir de la case a. Trop long, il est coupé, mais jamais au milieu d'une lettre accentuée.
fn t_set(tape: &mut [u8], a: usize, cap: usize, t: &[u8]) {
    let mut n = t.len();
    if n > cap {
        n = cap;
        while n > 0 && t[n] & 0xC0 == 0x80 {
            n -= 1;
        }
    }
    tape[a..a + n].copy_from_slice(&t[..n]);
    tape[a + n] = 0;
}

"#;

fn gen_rust(p: &Program, mut out: impl Write) -> io::Result<()> {
    let moves_ptr = p.ops.iter().any(|op| {
        matches!(op.kind, OpKind::Move | OpKind::ScanR | OpKind::ScanL | OpKind::Goto | OpKind::Call)
    });
    let uses_in = p.ops.iter().any(|op| matches!(op.kind, OpKind::In));
    let uses_readstr = p.ops.iter().any(|op| matches!(op.kind, OpKind::ReadStr))
        || p.texts.iter().any(|t| matches!(t, TextOp::Read(_)));
    let uses_input = uses_in || uses_readstr;

    writeln!(out, "// Fichier généré automatiquement par bfc-rs. Ne pas éditer à la main.")?;
    writeln!(out, "#![allow(unknown_lints, static_mut_refs, unused_assignments, unused_mut, unused_variables, dead_code, unused_parens)]")?;
    if p.os {
        out.write_all(OS_PRELUDE.as_bytes())?;
    } else {
        let mut imports = vec!["self", "Write"];
        if uses_in {
            imports.push("Read");
        }
        if uses_readstr {
            imports.push("BufRead");
        }
        writeln!(out, "use std::io::{{{}}};", imports.join(", "))?;
        writeln!(out)?;
    }
    if p.mems.iter().any(|m| matches!(m.kind, 'P' | 'Q' | 'O')) {
        writeln!(out, "#[allow(unknown_lints, static_mut_refs)]")?;
        writeln!(out, "const STK_N: usize = 1_000_000;")?;
        writeln!(out, "static mut STK: [u32; STK_N] = [0; STK_N];")?;
        writeln!(out, "static mut SP: usize = 0;")?;
        writeln!(out)?;
    }

    if !p.texts.is_empty() {
        out.write_all(TEXT_HELPERS.as_bytes())?;
    }

    // On sépare le corps des fonctions du programme principal
    let mut funcs: Vec<Vec<Op>> = Vec::new();
    let mut main_ops: Vec<Op> = Vec::new();
    let mut current: Option<usize> = None;
    for op in &p.ops {
        match op.kind {
            OpKind::FnStart => {
                funcs.push(Vec::new());
                current = Some(funcs.len() - 1);
            }
            OpKind::FnEnd => current = None,
            _ => match current {
                Some(f) => funcs[f].push(*op),
                None => main_ops.push(*op),
            },
        }
    }

    // Chaque fonction devient une fonction Rust : f0, f1, ...
    for (k, body) in funcs.iter().enumerate() {
        write!(
            out,
            "fn f{}(tape: &mut [u8; {}], pp: &mut usize, out: &mut {}",
            k,
            TAPE_SIZE,
            if p.os { "Screen" } else { "io::BufWriter<io::StdoutLock<'static>>" }
        )?;
        if uses_input {
            write!(out, ", stdin_lock: &mut {}", if p.os { "Keyboard" } else { "io::StdinLock<'static>" })?;
        }
        writeln!(out, ") {{")?;
        writeln!(out, "    let mut ptr: usize = *pp;")?;
        gen_ops(p, body, &mut out, uses_input, true)?;
        writeln!(out, "    *pp = ptr;")?;
        writeln!(out, "}}")?;
        writeln!(out)?;
    }

    if p.os {
        writeln!(out, "#[no_mangle]")?;
        writeln!(out, "pub extern \"C\" fn bf_main() -> ! {{")?;
    } else {
        writeln!(out, "fn main() {{")?;
    }
    writeln!(out, "    let mut tape: [u8; {}] = [0; {}];", TAPE_SIZE, TAPE_SIZE)?;
    if moves_ptr {
        writeln!(out, "    let mut ptr: usize = 0;")?;
    } else {
        writeln!(out, "    let ptr: usize = 0;")?;
    }
    if uses_input {
        if p.os {
            writeln!(out, "    let mut stdin_lock = Keyboard;")?;
        } else {
            writeln!(out, "    let stdin = io::stdin();")?;
            writeln!(out, "    let mut stdin_lock = stdin.lock();")?;
        }
    }
    if p.os {
        writeln!(out, "    let mut out = Screen;")?;
        writeln!(out, "    out.init();")?;
    } else {
        writeln!(out, "    let stdout = io::stdout();")?;
        writeln!(out, "    let mut out = io::BufWriter::new(stdout.lock());")?;
    }
    writeln!(out)?;

    gen_ops(p, &main_ops, &mut out, uses_input, false)?;

    writeln!(out, "    out.flush().unwrap();")?;
    if p.os {
        writeln!(out, "    halt()")?;
    }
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
    let mut os = false;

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
            "--os" => os = true,
            "--help" => {
                println!("usage: bfc <source.bf> [-o output] [--os] [--keep-rs] [--stats] [--emit-rs]");
                println!("Options:");
                println!("  -o <output>     nom du binaire de sortie (défaut: a.out)");
                println!("  --os            programme qui démarre sans système (à lancer dans QEMU)");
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

    let tokens = lex(&read_file(&src_path));
    check_brackets(&tokens);
    let tokens = expand_elseif(tokens);
    if !os {
        // Linux interdit à un programme de toucher aux vraies adresses : il serait arrêté aussitôt
        let machine = |t: &&Token| match &t.tok {
            Tok::Load(a, _) | Tok::Store(_, a) | Tok::StoreNum(_, a) => a.is_machine(),
            _ => false,
        };
        if let Some(t) = tokens.iter().find(machine) {
            lex_error(t.line, "M[adresse] touche à la vraie mémoire de la machine : compilez avec --os");
        }
    }
    let (src, texts, text_ops) = lower(&tokens);

    let mut prog = compile_to_ir(&src, texts, text_ops);
    prog.ops = optimize_loops(&prog.ops);
    prog.os = os;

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
        let mut cmd = Command::new("rustc");
        cmd.args(["-O", "-o", &out_name, &rs_path]);
        let ld_path = format!("/tmp/bfc_{}.ld", std::process::id());
        if os {
            fs::write(&ld_path, OS_LINK).unwrap_or_else(|e| {
                eprintln!("Impossible de créer {}: {}", ld_path, e);
                exit(1);
            });
            cmd.args(["--edition", "2021", "--target", "x86_64-unknown-linux-gnu"]);
            for opt in ["panic=abort", "relocation-model=static", "no-redzone=yes", "strip=symbols", "default-linker-libraries=no"] {
                cmd.args(["-C", opt]);
            }
            for opt in ["-nostartfiles", "-nostdlib", "-static", "-Wl,-z,norelro", "-Wl,--build-id=none", "-Wl,-z,max-page-size=4096"] {
                cmd.args(["-C", &format!("link-arg={}", opt)]);
            }
            cmd.args(["-C", &format!("link-arg=-Wl,-T,{}", ld_path)]);
        }
        let status = cmd
            .status()
            .expect("Impossible d'exécuter rustc (est-il installé et dans le PATH ?)");

        if os {
            let _ = fs::remove_file(&ld_path);
        }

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
        if os {
            eprintln!("À lancer avec : qemu-system-x86_64 -kernel {}", out_name);
        }
    }
}

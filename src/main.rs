use core::fmt;
use fancy_regex::Regex;
use std::collections::HashMap;
use std::env;
use std::fs;
use strum_macros::FromRepr;

static REGEXEXPRS: &[&str] = &[
    r"//[^\n]+",                                                                  //Comments
    r"(?<=\!)([^\s\(\)\!\;\.\$]+)",                                               //Macro
    r"(?<=[\$])([^\s\(\)\!\;\.\$]+)",                                             //Ghost variables
    r"\.",                                                                        //Function start
    r"\(",                                                                        //Open bracket
    r"\)",                                                                        //Closing bracket
    r"(?<!([!$]|[^\s\(\)\!\;\.$]))([^\s\(\)\!\;\.$]+)(?!([.]|[^\s\(\)\!\;\.$]))", //variable id
    r"(?<=[\)\.]|[^\s\(\)\!\;\.])\s(?=[\(\!]|[^\s\(\)\!\;\.])", //Function application
    r";",                                                       //Semicolon
];

#[derive(Debug, FromRepr, PartialEq, Clone)]
enum Ttype {
    Comment,
    Macro,
    Ghost,
    FuncPoint,
    OpenBrack,
    CloseBrack,
    Id,
    Apply,
    End,
}

#[derive(Debug, Clone)]
struct Token {
    t_type: Ttype,
    data: String,
}

#[derive(Clone, PartialEq)]
enum Stree {
    Macro(String),                         //Macros
    Id(String),                            //Variable id
    GhostId(String, isize),                //Ghost variable id
    Ghost(Vec<String>, Box<Stree>, isize), //Defining ghost variables for func
    Func(Vec<Stree>),                      //Functions
    Apply(Box<Stree>, Vec<Stree>),         //Applying parameters to function
}

impl Stree {
    fn as_box(self) -> Box<Stree> {
        Box::new(self)
    }
    fn display(&self, indent: usize, debug: bool) -> String {
        let indents = ["  ".to_string()]
            .iter()
            .cycle()
            .take(indent)
            .map(|a| a.to_string())
            .collect::<String>();
        match self {
            Self::Ghost(strs, a, i) => {
                let st = format!(
                    "${}",
                    strs.iter()
                        .map(|a| a.to_string())
                        .reduce(|a, b| format!("{}${}", a, b))
                        .unwrap()
                );
                if debug {
                    format!("({}{}{})", i, st, a.display(indent, debug))
                } else {
                    format!("({}{})", st, a.display(indent, debug))
                }
            }
            Self::Func(v) => {
                let mut sts = v
                    .iter()
                    .map(|a| a.display(indent + 1, debug))
                    .collect::<Vec<String>>();
                if sts.len() == 1 {
                    return format!(".{}", sts[0]);
                }
                sts[0] = format!("{}  {};", indents, sts[0]);
                format!(
                    ".(\n{}\n{})",
                    sts.iter()
                        .map(|a| a.to_string())
                        .reduce(|a, b| format!("{}\n{}  {};", a, indents, b))
                        .unwrap(),
                    indents
                )
            }
            Self::Macro(s) => format!("!{}", s),
            Self::Id(s) => s.to_string(),
            Self::GhostId(s, amt) => {
                if debug {
                    format!("{}${}", amt, s)
                } else {
                    s.clone()
                }
            }
            Self::Apply(a, v) => {
                let mut sts = vec![a.display(0, debug)];
                sts.extend(v.iter().map(|a| a.display(0, debug)));
                let s = sts
                    .iter()
                    .map(|a| a.to_string())
                    .reduce(|a, b| format!("{} {}", a, b))
                    .unwrap();
                format!("({})", s)
            }
        }
    }
}
impl fmt::Display for Stree {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{}", self.display(0, false))
    }
}

impl fmt::Debug for Stree {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{}", self.display(0, true))
    }
}

#[derive(Debug, Clone)]
enum VarData {
    Ghost(String),
    Func(Box<Stree>),
}

impl VarData {
    fn display(&self) -> String {
        match self {
            VarData::Ghost(s) => s.to_string(),
            VarData::Func(a) => a.display(0, false),
        }
    }
}

impl fmt::Display for VarData {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{}", self.display())
    }
}

#[derive(Debug)]
enum OutData {
    Func(Box<Stree>),
    Run(Box<Stree>),
    Return(Box<OutData>),
    Assign(String, Box<Stree>),
    Null(),
}

impl OutData {
    fn as_box(self) -> Box<OutData> {
        Box::new(self)
    }
    fn unwrap(self) -> Stree {
        match self {
            OutData::Func(a) => *a,
            OutData::Run(a) => Stree::Apply(Stree::Macro("do".to_string()).as_box(), vec![*a]),
            OutData::Return(a) => Stree::Apply(
                Stree::Macro("return".to_string()).as_box(),
                vec![a.unwrap()],
            ),
            OutData::Assign(s, a) => Stree::Apply(
                Stree::Macro("assign".to_string()).as_box(),
                vec![Stree::Id(s), *a],
            ),
            _ => panic!("Cannot unwrap partial function"),
        }
    }
}

fn get_prog() -> String {
    let args: Vec<String> = env::args().collect();
    let mut path = env::current_dir().unwrap();
    path.push(args[1].clone());
    fs::read_to_string(&path)
        .unwrap_or_else(|_| panic!("Unable to open file at {}", path.display()))
}

fn get_tokens(s: String) -> Vec<Token> {
    let regexs: Vec<Regex> = REGEXEXPRS.iter().map(|x| Regex::new(x).unwrap()).collect();
    let mut mats: Vec<(usize, usize, &str, usize)> = vec![];
    for (i, re) in regexs.iter().enumerate() {
        let matches = re.find_iter(&s);
        let caps = re.captures_iter(&s);
        for (mat, cap) in matches.zip(caps) {
            mats.push((
                mat.clone().unwrap().start(),
                mat.unwrap().end(),
                cap.unwrap().get(0).unwrap().as_str(),
                i,
            ))
        }
    }
    mats.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| (a.1 - a.0).cmp(&(b.1 - b.0))));
    mats.iter()
        .map(|x| Token {
            t_type: Ttype::from_repr(x.3).unwrap(),
            data: x.2.to_string(),
        })
        .collect()
}

fn get_syntax(t: Vec<Token>, ghosts: HashMap<String, isize>, amt: isize) -> Vec<Stree> {
    let mut stree_vec: Vec<Stree> = vec![];
    let mut statements: Vec<Vec<Token>> = vec![];
    let mut current_statement: Vec<Token> = vec![];
    let mut scope = 0;
    for token in t.clone() {
        match &token.t_type {
            Ttype::OpenBrack => {
                scope += 1;
                current_statement.push(token);
            }
            Ttype::CloseBrack => {
                scope -= 1;
                current_statement.push(token);
            }
            Ttype::End => {
                if scope == 0 {
                    statements.push(current_statement);
                    current_statement = vec![];
                } else {
                    current_statement.push(token);
                }
            }
            _ => current_statement.push(token),
        }
    }
    if t.last().unwrap().t_type != Ttype::End {
        statements.push(current_statement);
    }
    for s in statements {
        stree_vec.push(get_statement(s, ghosts.clone(), amt));
    }
    stree_vec
}

fn get_statement(s: Vec<Token>, ghosts: HashMap<String, isize>, amt: isize) -> Stree {
    match s[0].t_type {
        Ttype::Macro => Stree::Apply(
            Stree::Macro(s[0].data.clone()).as_box(),
            eval_statement(s[2..].to_vec(), ghosts, amt),
        ),

        Ttype::Id => {
            if let Some(i) = ghosts.get(&s[0].data) {
                if s.len() == 1 {
                    return Stree::GhostId(s[0].data.clone(), *i);
                }
                return Stree::Apply(
                    Stree::GhostId(s[0].data.clone(), *i).as_box(),
                    eval_statement(s[2..].to_vec(), ghosts, amt),
                );
            }
            if s.len() == 1 {
                return Stree::Id(s[0].data.clone());
            }
            Stree::Apply(
                Stree::Id(s[0].data.clone()).as_box(),
                eval_statement(s[2..].to_vec(), ghosts, amt),
            )
        }
        Ttype::Ghost => {
            let mut strs: Vec<String> = vec![];
            let mut hash = ghosts.clone();
            let mut i = 0;
            for t in s.clone() {
                if t.t_type != Ttype::Ghost {
                    break;
                }
                strs.push(t.data);
                hash.insert(strs[i].clone(), amt);
                i += 1;
            }
            Stree::Ghost(
                strs,
                get_statement(s[i..].to_vec(), hash, amt + 1).as_box(),
                amt,
            )
        }
        Ttype::FuncPoint => Stree::Func(get_syntax(s[1..].to_vec(), ghosts, amt)),
        Ttype::OpenBrack => {
            let mut scope = 0;
            let mut i = 0;
            for t in &s {
                match t.t_type {
                    Ttype::OpenBrack => scope += 1,
                    Ttype::CloseBrack => {
                        if scope == 1 {
                            break;
                        } else {
                            scope -= 1
                        }
                    }
                    _ => {}
                }
                i += 1;
            }
            if i >= s.len() - 1 {
                return get_statement(s[1..i].to_vec(), ghosts.clone(), amt);
            }
            Stree::Apply(
                get_statement(s[1..i].to_vec(), ghosts.clone(), amt).as_box(),
                eval_statement(s[i + 2..s.len()].to_vec(), ghosts, amt),
            )
        }
        _ => panic!("Syntax error {:?}", s),
    }
}

fn eval_statement(tokens: Vec<Token>, ghosts: HashMap<String, isize>, amt: isize) -> Vec<Stree> {
    let mut strees: Vec<Stree> = vec![];
    let mut exprs: Vec<Vec<Token>> = vec![];
    let mut current_expr: Vec<Token> = vec![];
    let mut scope = 0;
    for t in tokens.clone() {
        match t.t_type {
            Ttype::OpenBrack => {
                current_expr.push(t);
                scope += 1;
            }
            Ttype::CloseBrack => {
                current_expr.push(t);
                scope -= 1;
            }
            Ttype::Apply => {
                if scope != 0 {
                    current_expr.push(t);
                } else {
                    exprs.push(current_expr);
                    current_expr = vec![];
                }
            }
            _ => current_expr.push(t),
        }
    }
    exprs.push(current_expr);
    for expr in exprs {
        strees.push(eval_expr(expr, ghosts.clone(), amt));
    }
    strees
}

fn eval_expr(expr: Vec<Token>, ghosts: HashMap<String, isize>, amt: isize) -> Stree {
    match expr[0].t_type {
        Ttype::Id => {
            if let Some(i) = ghosts.get(&expr[0].data) {
                return Stree::GhostId(expr[0].clone().data, *i);
            }
            Stree::Id(expr[0].clone().data)
        }
        Ttype::Macro => Stree::Macro(expr[0].clone().data),
        Ttype::OpenBrack => {
            if expr[expr.len() - 1].t_type == Ttype::CloseBrack {
                get_statement(expr[1..expr.len() - 1].to_vec(), ghosts, amt)
            } else {
                let mut scope = 0;
                let i = 0;
                for t in &expr {
                    match t.t_type {
                        Ttype::OpenBrack => scope += 1,
                        Ttype::CloseBrack => {
                            if scope == 1 {
                                break;
                            } else {
                                scope -= 1
                            }
                        }
                        _ => {}
                    }
                }
                Stree::Apply(
                    get_statement(expr[1..i].to_vec(), ghosts.clone(), amt).as_box(),
                    eval_statement(expr[i + 1..expr.len() - 1].to_vec(), ghosts, amt),
                )
            }
        }
        _ => panic!("Syntax error"),
    }
}

fn run_synt(synt: Vec<Stree>, mut vars: HashMap<(String, isize), VarData>) -> OutData {
    let mut return_data: OutData = OutData::Null();
    let mut queue = synt.clone();
    while !queue.is_empty() {
        let s = queue[0].clone();
        queue = queue[1..].to_vec();
        let out_data: OutData = match s.clone() {
            Stree::Apply(a, v) => {
                let a = reduce(replace_vars(*a, vars.clone(), false));
                match a {
                    Stree::Macro(st) => do_macro(st, v, vars.clone()),
                    Stree::Id(_) => {
                        let var =
                            &VarData::Func(reduce(replace_vars(a, vars.clone(), false)).as_box());
                        if let &VarData::Func(_) = &var {
                            do_func(var, v, vars.clone())
                        } else {
                            panic!("aaa")
                        }
                    }
                    Stree::Func(_) => do_func(&VarData::Func(a.as_box()), v, vars.clone()),
                    Stree::Ghost(_, _, _) => do_func(&VarData::Func(a.as_box()), v, vars.clone()),
                    _ => panic!("Runtime error {:?}", a),
                }
            }

            Stree::Ghost(sts, a, _) => {
                let mut new_vars = vars.clone();
                let _ = sts
                    .iter()
                    .map(|st| new_vars.insert((st.clone(), -1), VarData::Ghost(st.clone())));
                OutData::Return(run_synt([*a].to_vec(), new_vars).as_box())
            }
            Stree::Func(v) => OutData::Return(run_synt(v, vars.clone()).as_box()),
            Stree::Id(st) => {
                let var = vars
                    .get(&(st.clone(), -1))
                    .unwrap_or_else(|| panic!("No value assigned to {}", st));
                if let VarData::Func(a) = var {
                    run_synt(vec![*a.clone()], vars.clone())
                } else {
                    panic!("Variable \"{}\" does not have valid value", st);
                }
            }
            _ => panic!("Runtime error"),
        };
        match out_data {
            OutData::Return(a) => {
                return_data = *a;
                break;
            }
            OutData::Run(a) => {
                queue = [&[*a], &queue[..]].concat();
            }
            OutData::Assign(st, a) => {
                vars.insert((st, -1), VarData::Func(a));
            }
            OutData::Null() => {}
            OutData::Func(_) => return_data = out_data,
            _ => panic!("Unused function"),
        }
    }
    return_data
}
fn do_macro(st: String, v: Vec<Stree>, vars: HashMap<(String, isize), VarData>) -> OutData {
    let mut return_data: OutData = OutData::Null();
    match st.as_str() {
        "assign" => {
            if let Stree::Id(s) = v[0].clone() {
                return_data = OutData::Assign(
                    s.clone(),
                    reduce(replace_vars(v[1].clone(), vars, false)).as_box(),
                );
            } else {
                panic!("Cannot assign value to {}", v[0].clone());
            }
        }
        "do" => {
            let s = replace_vars(v[0].clone(), vars, false);
            return_data = OutData::Return(OutData::Run(s.as_box()).as_box());
        }
        "print" => {
            println!("{}", reduce(replace_vars(v[0].clone(), vars, false)));
        }
        "return" => {
            let s = replace_vars(v[0].clone(), vars, false);
            return_data = OutData::Return(OutData::Func(s.as_box()).as_box());
        }
        "debug" => {
            println!("{:?}", reduce(replace_vars(v[0].clone(), vars, false)));
        }
        "debugas" => {
            println!("{:?}", v[0].clone())
        }

        _ => panic!("Not a macro"),
    }
    return_data
}

fn replace_vars(s: Stree, vars: HashMap<(String, isize), VarData>, ghost: bool) -> Stree {
    match s {
        Stree::Apply(a, b) => Stree::Apply(
            replace_vars(*a, vars.clone(), ghost).as_box(),
            b.iter()
                .map(|x| replace_vars(x.clone(), vars.clone(), ghost))
                .collect(),
        ),
        Stree::Ghost(sts, a, i) => {
            let mut new_vars = vars.clone();
            sts.iter().for_each(|x| {
                let _ = new_vars.insert(
                    (x.clone(), i),
                    if !ghost {
                        VarData::Func(Stree::Id(x.clone()).as_box())
                    } else {
                        VarData::Func(Stree::GhostId(x.clone(), i).as_box())
                    },
                );
            });
            Stree::Ghost(sts, replace_vars(*a, new_vars, ghost).as_box(), i)
        }
        Stree::Func(a) => Stree::Func(
            a.iter()
                .map(|x| replace_vars(x.clone(), vars.clone(), ghost))
                .collect(),
        ),
        Stree::Id(ref a) => {
            if !ghost {
                let var = vars
                    .get(&(a.clone(), -1))
                    .unwrap_or(&VarData::Func(Stree::Id(a.clone()).as_box()))
                    .clone();
                if let VarData::Func(b) = var {
                    if let Stree::Id(c) = *b.clone()
                        && c == *a
                    {
                        return *b;
                    }
                    return replace_vars(*b, vars, ghost);
                } else {
                    panic!("Invalid variable");
                }
            }
            s
        }
        Stree::GhostId(ref a, ref i) => {
            if ghost {
                let var = vars
                    .get(&(a.clone(), *i))
                    .unwrap_or(&VarData::Func(Stree::GhostId(a.clone(), *i).as_box()))
                    .clone();
                if let VarData::Func(b) = var {
                    if let Stree::GhostId(c, j) = *b.clone()
                        && c == *a
                        && *i == j
                    {
                        return *b;
                    }
                    return replace_vars(*b, vars, ghost);
                } else {
                    panic!("Invalid variable");
                }
            }
            s
        }
        _ => s,
    }
}

fn do_func(func: &VarData, v: Vec<Stree>, vars: HashMap<(String, isize), VarData>) -> OutData {
    let mut return_data: OutData = OutData::Null();
    let v: Vec<Stree> = v
        .iter()
        .map(|a| {
            let b = reduce(replace_vars(a.clone(), vars.clone(), false).clone()).clone();
            if let Stree::Ghost(strs, c, i) = b.clone()
                && let Stree::Func(w) = *c
            {
                let mut x = vec![];
                w.iter().for_each(|d| {
                    if let Stree::Func(mut y) = d.clone() {
                        x.append(&mut y);
                    } else {
                        x.push(d.clone());
                    }
                });
                return Stree::Ghost(strs, Stree::Func(x).as_box(), i);
            }
            b
        })
        .collect();
    match func {
        VarData::Func(a) => {
            if let Stree::Ghost(sts, s, j) = *a.clone() {
                if sts.len() != v.len() {
                    panic!("Function parameters unmatched");
                }
                let mut new_vars = HashMap::new();
                for i in 0..v.len() {
                    new_vars.insert((sts[i].clone(), j), VarData::Func(v[i].clone().as_box()));
                }
                return_data = run_synt([replace_vars(*s, new_vars, true)].to_vec(), vars);
            }
        }
        _ => panic!("A ghost variable is not a function"),
    }
    return_data
}

fn append_ghosts(s: Stree) -> Stree {
    match s {
        Stree::GhostId(st, i) => Stree::GhostId(st, i + 1),
        Stree::Ghost(sts, a, i) => Stree::Ghost(sts, append_ghosts(*a).as_box(), i + 1),
        Stree::Macro(_) => s,
        Stree::Func(v) => Stree::Func(v.iter().map(|x| append_ghosts(x.clone())).collect()),
        Stree::Apply(a, v) => Stree::Apply(
            append_ghosts(*a.clone()).as_box(),
            v.iter().map(|x| append_ghosts(x.clone())).collect(),
        ),
        Stree::Id(_) => s,
    }
}

fn reduce(s: Stree) -> Stree {
    match s {
        Stree::Id(_) => s,
        Stree::GhostId(_, _) => s,
        Stree::Macro(_) => s,
        Stree::Ghost(strs, a, i) => Stree::Ghost(strs, reduce(*a).as_box(), i),
        Stree::Func(v) => {
            let mut x = vec![];
            let _: Vec<Stree> = v
                .iter()
                .map(|a| {
                    let b = reduce(a.clone());
                    if let Stree::Func(mut w) = b.clone() {
                        x.append(&mut w);
                    } else {
                        x.push(b.clone());
                    }
                    b
                })
                .collect();
            Stree::Func(x)
        }
        Stree::Apply(sta, stv) => {
            let (a, v) = unwrap_apply(sta, stv.clone());
            if let Stree::Ghost(strs, b, j) = *a.clone() {
                if strs.len() > v.len() {
                    let nstrs = strs[v.len()..strs.len()].to_vec();
                    let mut h = HashMap::new();
                    for i in 0..v.len() {
                        h.insert(
                            (strs[i].clone(), j),
                            VarData::Func(append_ghosts(reduce(v[i].clone())).as_box()),
                        );
                    }
                    let c = replace_vars(*b, h, true);
                    let e = Stree::Ghost(nstrs, reduce(c).as_box(), j);
                    return e;
                } else if strs.len() < v.len() {
                    panic!("Too many parameters");
                }
                let mut h = HashMap::new();
                for i in 0..strs.len() {
                    h.insert(
                        (strs[i].clone(), j),
                        VarData::Func(append_ghosts(reduce(v[i].clone())).as_box()),
                    );
                }
                return replace_vars(*b, h, true);
            }
            Stree::Apply(
                reduce(*a).as_box(),
                v.iter().map(|c| reduce(c.clone()).clone()).collect(),
            )
        }
    }
}

fn unwrap_apply(sta: Box<Stree>, mut stv: Vec<Stree>) -> (Box<Stree>, Vec<Stree>) {
    if let Stree::Apply(a, v) = *sta {
        let (outa, mut outv) = unwrap_apply(a, v);
        outv.append(&mut stv);
        (outa, outv)
    } else {
        (sta, stv)
    }
}

fn main() {
    let contents = get_prog();
    //println!("{:?}", contents);
    let t = get_tokens(contents);
    for to in &t {
        //println!("{:?}: \"{}\"", to.t_type, to.data);
    }
    let synt = get_syntax(t, HashMap::new(), 0);
    for s in synt.iter() {
        //println!("{};", s);
    }
    run_synt(synt, HashMap::new());
}

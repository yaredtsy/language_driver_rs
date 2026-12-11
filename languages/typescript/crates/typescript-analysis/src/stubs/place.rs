//! Reading one stub sentence (`"arg0.return -> return.result"`) into data. Written by hand: the grammar is a dozen lines.
//!
//! ```text
//! flow  = place "->" place        wraps = place "wraps" place        keeps = place
//! place = base ( "." step )*
//! base  = "arg" N | "this" | "return" | "outer.arg" N | "key(" plain ")"
//! step  = "return" | "param" N | "result" | "member(" name ")"
//! ```
//!
//! Spaces: around `->` any number, around `wraps` at least one, at the ends of the sentence any; none inside a place.

use super::model::{
    Base, Flow, Place, Plain, Sentence, Step, StubProblemKind, Target, TargetKind, Wraps,
};

/// Which field of the file a sentence was written in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Field {
    Flow,
    Wraps,
    Keeps,
}

/// Reads one sentence of `field`, written in a row about `target`. A sentence that cannot be read is data for the user, not a failed step.
pub(crate) fn read(field: Field, text: &str, target: &Target) -> Result<Sentence, StubProblemKind> {
    let mut reader = Reader { text, rest: text };
    reader.spaces();
    let sentence = match field {
        Field::Flow => {
            let from = reader.place()?;
            reader.spaces();
            reader.expect("->")?;
            reader.spaces();
            let to = reader.place()?;
            Sentence::Flow(Flow { from, to })
        }
        Field::Wraps => {
            let outer = reader.place()?;
            reader.at_least_one_space()?;
            reader.expect("wraps")?;
            reader.at_least_one_space()?;
            let inner = reader.place()?;
            Sentence::Wraps(Wraps { outer, inner })
        }
        Field::Keeps => Sentence::Keeps(reader.place()?),
    };
    reader.spaces();
    if !reader.rest.is_empty() {
        return Err(reader.stopped());
    }
    check(&sentence, target)?;
    Ok(sentence)
}

struct Reader<'a> {
    text: &'a str,
    rest: &'a str,
}

impl Reader<'_> {
    /// The refusal for "reading stopped here".
    fn stopped(&self) -> StubProblemKind {
        StubProblemKind::NotASentence {
            offset: self.text.len() - self.rest.len(),
        }
    }

    fn spaces(&mut self) -> usize {
        let before = self.rest.len();
        self.rest = self.rest.trim_start_matches(' ');
        before - self.rest.len()
    }

    fn at_least_one_space(&mut self) -> Result<(), StubProblemKind> {
        if self.spaces() == 0 {
            return Err(self.stopped());
        }
        Ok(())
    }

    /// Takes `word` off the front, or is the refusal.
    fn expect(&mut self, word: &str) -> Result<(), StubProblemKind> {
        match self.rest.strip_prefix(word) {
            Some(after) => {
                self.rest = after;
                Ok(())
            }
            None => Err(self.stopped()),
        }
    }

    fn eat(&mut self, word: &str) -> bool {
        self.expect(word).is_ok()
    }

    /// `N`: `0` or a number with no leading zero that fits a `u32`. A refusal points at the first digit.
    fn number(&mut self) -> Result<u32, StubProblemKind> {
        let digits = self.rest.bytes().take_while(u8::is_ascii_digit).count();
        let (number, after) = self.rest.split_at(digits);
        if digits == 0 || (digits > 1 && number.starts_with('0')) {
            return Err(self.stopped());
        }
        let value = number.parse::<u32>().map_err(|_| self.stopped())?;
        self.rest = after;
        Ok(value)
    }

    fn plain(&mut self) -> Result<Plain, StubProblemKind> {
        if self.eat("arg") {
            Ok(Plain::Arg(self.number()?))
        } else if self.eat("this") {
            Ok(Plain::This)
        } else if self.eat("return") {
            Ok(Plain::Return)
        } else if self.eat("outer.") {
            self.expect("arg")?;
            Ok(Plain::Outer(self.number()?))
        } else {
            Err(self.stopped())
        }
    }

    fn name(&mut self) -> Result<Box<str>, StubProblemKind> {
        let is_start = |c: char| c.is_ascii_alphabetic() || c == '_' || c == '$';
        let end = self
            .rest
            .char_indices()
            .find(|&(i, c)| !(is_start(c) || (i > 0 && c.is_ascii_digit())))
            .map_or(self.rest.len(), |(i, _)| i);
        if end == 0 {
            return Err(self.stopped());
        }
        let (name, after) = self.rest.split_at(end);
        self.rest = after;
        Ok(name.into())
    }

    fn step(&mut self) -> Result<Step, StubProblemKind> {
        if self.eat("return") {
            Ok(Step::Return)
        } else if self.eat("param") {
            Ok(Step::Param(self.number()?))
        } else if self.eat("result") {
            Ok(Step::Result)
        } else if self.eat("member(") {
            let name = self.name()?;
            self.expect(")")?;
            Ok(Step::Member(name))
        } else {
            Err(self.stopped())
        }
    }

    fn place(&mut self) -> Result<Place, StubProblemKind> {
        if self.eat("key(") {
            // 🦀 `Base::Key` holds a `Plain`, so key-in-key is not a value: the reader must refuse it before it can build one.
            let shape = StubProblemKind::KeyNotABareBase;
            if self.rest.starts_with("key(") {
                return Err(shape);
            }
            let plain = self.plain()?;
            if self.rest.starts_with('.') {
                return Err(shape);
            }
            self.expect(")")?;
            if self.rest.starts_with('.') {
                return Err(shape);
            }
            return Ok(Place {
                base: Base::Key(plain),
                steps: Vec::new(),
            });
        }
        let base = Base::Plain(self.plain()?);
        let mut steps = Vec::new();
        while self.eat(".") {
            steps.push(self.step()?);
        }
        Ok(Place { base, steps })
    }
}

/// The refusals that depend on the sentence's kind or on the row it is written in.
fn check(sentence: &Sentence, target: &Target) -> Result<(), StubProblemKind> {
    let places: Vec<&Place> = match sentence {
        Sentence::Flow(Flow { from, to }) => vec![from, to],
        Sentence::Wraps(Wraps { outer, inner }) => vec![outer, inner],
        Sentence::Keeps(place) => vec![place],
    };
    if !matches!(sentence, Sentence::Flow(_))
        && places.iter().any(|p| matches!(p.base, Base::Key(_)))
    {
        return Err(StubProblemKind::KeyInWrapsOrKeeps);
    }
    for place in &places {
        let (Base::Plain(base) | Base::Key(base)) = &place.base;
        match (target.kind, base) {
            (TargetKind::Type, Plain::This) => {}
            (TargetKind::Type, _) => return Err(StubProblemKind::TypeRowBaseNotThis),
            (TargetKind::Function, Plain::This) if target.name.len() < 2 => {
                return Err(StubProblemKind::ThisWithoutReceiver);
            }
            (TargetKind::Function, Plain::Outer(_)) if target.calls == 0 => {
                return Err(StubProblemKind::OuterWithoutEarlierCall);
            }
            _ => {}
        }
    }
    if let Sentence::Flow(Flow { to, .. }) = sentence
        && to.steps.is_empty()
        && matches!(
            to.base,
            Base::Plain(Plain::Arg(_) | Plain::Outer(_) | Plain::This)
        )
    {
        return Err(StubProblemKind::FlowIntoCallerPlace);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn target(kind: TargetKind, name: &str) -> Target {
        let calls = name.matches("()").count() as u32;
        let bare = name.trim_end_matches("()");
        Target {
            kind,
            package: "pkg".into(),
            module: "pkg".into(),
            name: bare.split('.').map(Into::into).collect(),
            calls,
        }
    }

    fn func(name: &str) -> Target {
        target(TargetKind::Function, name)
    }

    fn plain_place(base: Plain, steps: Vec<Step>) -> Place {
        Place {
            base: Base::Plain(base),
            steps,
        }
    }

    fn member(name: &str) -> Step {
        Step::Member(name.into())
    }

    /// Reads `text`, and checks that its printed form reads back equal.
    fn ok(field: Field, text: &str, target: &Target) -> Sentence {
        let sentence = read(field, text, target).unwrap_or_else(|e| panic!("{text:?}: {e:?}"));
        let printed = sentence.to_string();
        assert_eq!(
            read(field, &printed, target),
            Ok(sentence.clone()),
            "{text:?} printed as {printed:?}"
        );
        sentence
    }

    fn refused(field: Field, text: &str, target: &Target) -> StubProblemKind {
        read(field, text, target).expect_err(text)
    }

    fn place_of(text: &str) -> Place {
        match ok(Field::Keeps, text, &func("Service.of")) {
            Sentence::Keeps(place) => place,
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn every_base_reads() {
        let t = func("Service.of()");
        let key = |p| Place {
            base: Base::Key(p),
            steps: vec![],
        };
        let cases = [
            ("arg0", plain_place(Plain::Arg(0), vec![])),
            ("arg12", plain_place(Plain::Arg(12), vec![])),
            ("this", plain_place(Plain::This, vec![])),
            ("return", plain_place(Plain::Return, vec![])),
            ("outer.arg1", plain_place(Plain::Outer(1), vec![])),
        ];
        for (text, expected) in cases {
            let Sentence::Keeps(place) = ok(Field::Keeps, text, &t) else {
                panic!()
            };
            assert_eq!(place, expected, "{text}");
        }
        let dotted = &t;
        for (text, expected) in [
            ("key(arg0)", key(Plain::Arg(0))),
            ("key(return)", key(Plain::Return)),
            ("key(this)", key(Plain::This)),
            ("key(outer.arg0)", key(Plain::Outer(0))),
        ] {
            let sentence = ok(Field::Flow, &format!("{text} -> return"), dotted);
            let Sentence::Flow(flow) = sentence else {
                panic!()
            };
            assert_eq!(flow.from, expected, "{text}");
        }
    }

    #[test]
    fn every_step_reads_and_chains() {
        assert_eq!(
            place_of("arg0.return"),
            plain_place(Plain::Arg(0), vec![Step::Return])
        );
        assert_eq!(
            place_of("arg0.param3"),
            plain_place(Plain::Arg(0), vec![Step::Param(3)])
        );
        assert_eq!(
            place_of("this.result"),
            plain_place(Plain::This, vec![Step::Result])
        );
        assert_eq!(
            place_of("arg0.member(getState)"),
            plain_place(Plain::Arg(0), vec![member("getState")])
        );
        assert_eq!(
            place_of("arg0.member($x_1)"),
            plain_place(Plain::Arg(0), vec![member("$x_1")])
        );
        assert_eq!(
            place_of("return.param0.param0.member(a).return.result"),
            plain_place(
                Plain::Return,
                vec![
                    Step::Param(0),
                    Step::Param(0),
                    member("a"),
                    Step::Return,
                    Step::Result
                ]
            )
        );
    }

    #[test]
    fn spaces_around_arrow_and_ends() {
        let t = func("f");
        let a = ok(Field::Flow, "arg0->return", &t);
        assert_eq!(a, ok(Field::Flow, "  arg0  ->  return ", &t));
        assert_eq!(a.to_string(), "arg0 -> return");
    }

    #[test]
    fn the_sentences_of_the_design_read() {
        use Field::{Flow as F, Keeps as K, Wraps as W};
        let ty = target(TargetKind::Type, "Key");
        let cases: Vec<(Field, &str, Target)> = vec![
            (F, "arg0 -> return", func("memo")),
            (W, "return wraps arg0", func("forwardRef")),
            (F, "arg0.return.result -> return.result", func("gen")),
            (F, "arg0.return -> return.result", func("sync")),
            (F, "arg0 -> return", func("Service.of")),
            (F, "arg0.return -> return.return", func("create()")),
            (F, "arg0.return -> return.param0.param0", func("create()")),
            (F, "return.param0.return -> return.return", func("create()")),
            (
                F,
                "arg0.return -> return.member(getState).return",
                func("create()"),
            ),
            (
                W,
                "return.member(mutate) wraps arg0.member(mutationFn)",
                func("useMutation"),
            ),
            (K, "arg0", func("JSON.stringify")),
            (F, "arg1.result -> key(arg0)", func("effect")),
            (F, "arg0.result -> key(outer.arg0)", func("effect()")),
            (F, "key(this) -> this.result", ty),
            (F, "arg0 -> key(return)", func("createContext")),
            (F, "key(arg0) -> return", func("useContext")),
        ];
        for (field, text, target) in cases {
            let sentence = ok(field, text, &target);
            assert_eq!(sentence.to_string(), text, "the one spelling");
        }
    }

    #[test]
    fn refusals_of_the_table() {
        use StubProblemKind as K;
        let f = func;
        let ty = target(TargetKind::Type, "Key");
        let flow = Field::Flow;
        assert_eq!(
            refused(flow, "return -> arg0", &f("f")),
            K::FlowIntoCallerPlace
        );
        assert_eq!(
            refused(flow, "return -> outer.arg0", &f("f()")),
            K::FlowIntoCallerPlace
        );
        assert_eq!(
            refused(flow, "arg0 -> this", &f("Service.of")),
            K::FlowIntoCallerPlace
        );
        assert_eq!(
            refused(flow, "key(this) -> this", &ty),
            K::FlowIntoCallerPlace
        );
        assert_eq!(
            refused(flow, "key(key(arg0)) -> return", &f("f")),
            K::KeyNotABareBase
        );
        assert_eq!(
            refused(flow, "key(arg0.member(x)) -> return", &f("f")),
            K::KeyNotABareBase
        );
        assert_eq!(
            refused(flow, "key(arg0).result -> return", &f("f")),
            K::KeyNotABareBase
        );
        assert_eq!(
            refused(Field::Wraps, "return wraps key(arg0)", &f("f")),
            K::KeyInWrapsOrKeeps
        );
        assert_eq!(
            refused(Field::Keeps, "key(arg0)", &f("f")),
            K::KeyInWrapsOrKeeps
        );
        assert_eq!(
            refused(flow, "this -> return", &f("memo")),
            K::ThisWithoutReceiver
        );
        assert_eq!(
            refused(flow, "outer.arg0 -> return", &f("fn")),
            K::OuterWithoutEarlierCall
        );
        assert_eq!(
            refused(flow, "return -> this.result", &ty),
            K::TypeRowBaseNotThis
        );
        assert_eq!(
            refused(flow, "arg0 -> this.result", &ty),
            K::TypeRowBaseNotThis
        );
    }

    #[test]
    fn grammar_refusals_carry_the_offset() {
        use StubProblemKind::NotASentence as At;
        let t = func("Service.of()");
        let at = |field, text: &str, offset| {
            assert_eq!(refused(field, text, &t), At { offset }, "{text:?}");
        };
        at(Field::Wraps, "returnwraps arg0", 6);
        at(Field::Keeps, "arg 0", 3);
        at(Field::Keeps, "arg01", 3);
        at(Field::Keeps, "arg4294967296", 3);
        at(Field::Keeps, "arg0.", 5);
        at(Field::Keeps, "arg0.member()", 12);
        at(Field::Keeps, "arg0.member(1x)", 12);
        at(Field::Keeps, "arg0.member(x", 13);
        at(Field::Flow, "arg0 -> return -> return", 15);
        at(Field::Flow, "", 0);
        at(Field::Keeps, "", 0);
        at(Field::Flow, "foo -> return", 0);
        at(Field::Flow, "arg0 return", 5);
        at(Field::Flow, "return wraps arg0", 7);
        at(Field::Wraps, "arg0 -> return", 5);
        at(Field::Wraps, "return wrapsarg0", 12);
        at(Field::Keeps, "arg0 arg1", 5);
        at(Field::Keeps, "outer.x", 6);
        at(Field::Keeps, "arg0.param", 10);
        at(Field::Keeps, "arg0\t", 4);
        // the largest number that fits is read
        assert!(read(Field::Keeps, "arg4294967295", &t).is_ok());
    }

    #[test]
    fn a_type_row_reads_this_only() {
        let ty = target(TargetKind::Type, "Key");
        assert!(read(Field::Flow, "key(this) -> this.result", &ty).is_ok());
        assert_eq!(
            refused(Field::Keeps, "return", &ty),
            StubProblemKind::TypeRowBaseNotThis
        );
    }
}

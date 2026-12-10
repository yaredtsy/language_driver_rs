use analyzer_core::outline::DefKind;
use tsrs_ast::{Symbol, SymbolFlags};
use tsrs_checker::{Checker, Type};

use super::collect::unwrap_expression;
use super::hierarchy::{callable_declarations, is_variable_like};
use super::resolve::is_signature_without_a_body;
use super::view::{
    Binary, Binding, Conditional, ElementAccess, NameToken, arguments_of, expression_of,
    initializer_of, properties_of,
};
use super::*;

/// A def's node that is a **named function expression handed over where it is written**: `xs.map(function step() {})`, `register(function step() {})`.
/// Not `const f = function step() {}` or `{ cb: function step() {} }` (a binding or a property: the name or the literal that holds it hands it over).
pub(super) fn is_handed_function_expression(node: P<Node>) -> bool {
    node.kind() == Kind::FunctionExpression && node.name().is_some() && handed_position(node, true)
}

/// Whether the value `name` stands for is **handed over** where it is written, and not called, read or tested: an argument of a call or of `new`, the
/// value of a property (`key: f`, and `{ f }`), an element of an array, an initializer or the right side of `=`, the value a function returns (`return
/// f`, an arrow's concise body), a JSX attribute's value or a JSX child. Through the wrappers that keep the value (`(f)`, `f as T`, `f satisfies T`,
/// `<T>f`, `f!`), the branches of a conditional, and the right side of `&&`, `||` and `??`.
///
/// Not a hand-over, though it names the value: a callee (`f()`, `(a ? f : g)()`), a tagged template's tag, a decorator, a JSX tag, a condition (`if (f)`,
/// `f ? a : b`), `typeof f`, a comparison, `!f`, the object of an access (`f.length`, `f[0]`), a template's substitution. Those are the language's other
/// sites or reads of the def, and drawing them as "passed" would say the def is given to something.
pub(super) fn is_handed_over(name: P<Node>) -> bool {
    handed_position(name, false)
}

/// Whether an **object literal** is handed over where it is written: the same positions as a name (`is_handed_over`), except that a literal that is only
/// bound (the initializer of a variable, a property value, a default) is made, not handed over: it is handed over by the name that holds it.
pub(super) fn literal_is_handed(literal: P<Node>) -> bool {
    handed_position(literal, true)
}

/// `is_handed_over` and `literal_is_handed`: where `value` is handed over. `creating`: the value is a literal or a function expression, which a binding
/// (an initializer, a property value, a default) only makes.
fn handed_position(value: P<Node>, creating: bool) -> bool {
    let mut at = value;
    loop {
        let Some(parent) = at.parent() else {
            return false;
        };
        match parent.kind() {
            Kind::ParenthesizedExpression
            | Kind::AsExpression
            | Kind::SatisfiesExpression
            | Kind::TypeAssertionExpression
            | Kind::NonNullExpression => at = parent,
            Kind::ConditionalExpression => {
                let Some(conditional) = Conditional::expect(parent) else {
                    return false;
                };
                if conditional.condition() == at {
                    return false;
                }
                at = parent;
            }
            Kind::BinaryExpression => {
                let Some(binary) = Binary::expect(parent) else {
                    return false;
                };
                if binary.right() != at {
                    return false;
                }
                match binary.operator() {
                    Kind::EqualsToken => {
                        return !matches!(
                            binary.left().kind(),
                            Kind::ObjectLiteralExpression | Kind::ArrayLiteralExpression
                        );
                    }
                    Kind::AmpersandAmpersandToken
                    | Kind::BarBarToken
                    | Kind::QuestionQuestionToken => at = parent,
                    _ => return false,
                }
            }
            Kind::CallExpression | Kind::NewExpression => {
                return expression_of(parent) != Some(at);
            }
            // `const { load } = api` and `({ load } = api)` read the members they name: the names are followed (`bound_member`), the initializer hands nothing over
            Kind::VariableDeclaration | Kind::Parameter
                if initializer_of(parent) == Some(at)
                    && parent.name().is_some_and(ast::is_binding_pattern) =>
            {
                return false;
            }
            Kind::PropertyAssignment
            | Kind::VariableDeclaration
            | Kind::Parameter
            | Kind::BindingElement
            | Kind::PropertyDeclaration => {
                return !creating && initializer_of(parent) == Some(at);
            }
            Kind::ArrowFunction => return parent.body() == Some(at),
            Kind::ShorthandPropertyAssignment
            | Kind::ArrayLiteralExpression
            | Kind::ReturnStatement
            | Kind::JsxExpression => return true,
            _ => return false,
        }
    }
}

/// A def a walked body hands over: made where an expression is, or named where a value is handed over (`is_handed_over`).
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct Handed<'p> {
    pub(crate) func: Func<'p>,
    /// Written inside an expression (a method or arrow of a literal, a named function expression) and not named: it has no place in the body where
    /// its name is. Otherwise it was named (`onClick={handleClose}`, `xs.map(parse)`, `{ f }`) and `at` says where.
    pub(crate) written: bool,
    /// The span of the name, in the file (absolute); `None` for a def that is written inside an expression. One `Handed` for each place a def is
    /// named, so a def named twice is two, each at its own site (D22).
    pub(crate) at: Option<Span>,
}

/// What the object patterns on the left of `=` in a body take (`Sem::assigned_defs`): the variables that get a def of the value, and the variables that get a
/// rest object holding one.
#[derive(Default)]
struct Assigned {
    defs: Vec<P<Symbol>>,
    rests: Vec<P<Symbol>>,
}

/// What reading one body found about hand-overs: the defs it hands over (each an edge), and what it hands over or calls that no edge covers.
pub(crate) struct HandOvers<'p> {
    pub(crate) handed: Vec<Handed<'p>>,
    pub(crate) uncovered: Vec<Uncovered>,
    /// The places a body names a signature that has no body (an interface's or a type literal's method, an abstract method) where a value is handed over
    /// (`use(w.write)`): no edge, since there is nothing to enter (D43), and counted once for each place (`signature_passed`, as Rust counts it, D44).
    pub(crate) signatures_passed: u64,
}

impl Sem {
    /// The functions `func`'s body hands over instead of calling: the defs it writes inside an expression (no place for a name: `at` is `None`), and the
    /// project functions it names where a value is handed over (`is_handed_over`: an argument, a property value, an element, an initializer, a return, a
    /// JSX value, a shorthand property), each with the span of the name. Only functions with a body. Whether anything calls them is the caller's
    /// question (the graph's edges). Not looked at: an element access (`api["load"]`), `f.bind(…)` and `f.call(…)`, and a class named as a value.
    pub(crate) fn handed_over<'p>(
        &'p self,
        func: Func<'p>,
        style: MarkerStyle<'_>,
    ) -> HandOvers<'p> {
        let mut uncovered: Vec<Uncovered> = Vec::new();
        let Some(body) = self.body(func, style) else {
            return HandOvers {
                handed: Vec::new(),
                uncovered,
                signatures_passed: 0,
            };
        };
        let mut found: Vec<Handed<'p>> = Vec::new();
        let mut signatures_passed = 0;
        // a function handed over where it is written, at its name: a named function expression (`xs.map(function step() {})`, the flag), and a
        // function written inside the call a name holds (`const record = Effect.fn("x")(function* () {})`: the outline gave it `wrappers`)
        if let Some(defs) = self.file_defs(func.file, style) {
            for &(def, handed) in &body.nested {
                let held = Func::def(func.file, def);
                let wrapped = !defs.outline.defs[def].wrappers.is_empty();
                if (handed || wrapped) && self.is_function_with_body(held, style) {
                    found.push(Handed {
                        func: held,
                        written: true,
                        at: Some(defs.outline.defs[def].name_range),
                    });
                }
            }
            // an object literal handed over where it is written hands over its function members, each at its own key
            for &literal in &body.lits {
                let mut carried = Vec::new();
                self.functions_of_literal(func.file, &defs, literal, &mut carried);
                for (held, key) in carried {
                    let handed = Handed {
                        func: held,
                        written: true,
                        at: Some(key),
                    };
                    if !found.contains(&handed) {
                        found.push(handed);
                    }
                }
            }
        }
        let _scope = self.region.enter();
        let Some(mut checker) = self.checker() else {
            return HandOvers {
                handed: Vec::new(),
                uncovered: Vec::new(),
                signatures_passed: 0,
            };
        };
        // the variables an object pattern on the left of `=` assigns a def, or a rest object that holds one, to (`({ load, ...others } = api)`)
        let mut assigned = Assigned::default();
        let mut patterns: Vec<Span> = Vec::new();
        for &(left, right) in &body.assigns {
            patterns.push(own_span(func.file.node.text(), left));
            let ty = checker.get_type_at_location(right);
            self.assigned_defs(&mut checker, left, ty, style, &mut assigned);
        }
        // what no edge covers: the function behind a `bind`, a `call` or an `apply`, and behind an element access with a literal key
        for &target in &body.binds {
            if !self
                .functions_named(&mut checker, target, style)
                .0
                .is_empty()
            {
                uncovered.push(Uncovered::Bind);
            }
        }
        for &target in &body.call_apply {
            // a name (`f.call(x)`), or a named function expression written there (`(function w() {…}).call(x)`, H12 b): a def that no edge draws. An anonymous
            // one is no def, and its calls are this body's.
            if !self
                .functions_named(&mut checker, target, style)
                .0
                .is_empty()
                || self
                    .named_function_expression_called_in_place(func, target, style)
                    .is_some()
            {
                uncovered.push(Uncovered::CallApply);
            }
        }
        for &access in &body.elems {
            let Some(access) = ElementAccess::expect(access) else {
                continue;
            };
            let key = access.argument();
            if ast::is_string_literal_like(key)
                && !self.functions_named(&mut checker, key, style).0.is_empty()
            {
                uncovered.push(Uncovered::ElementAccess);
            }
        }
        // a getter read by destructuring runs, and no property access is there to be its site
        for &element in &body.destructured {
            if bound_symbol(&mut checker, element).is_some_and(|symbol| {
                symbol
                    .declarations()
                    .iter()
                    .any(|declaration| declaration.kind() == Kind::GetAccessor)
            }) {
                uncovered.push(Uncovered::DestructuredAccessor);
            }
        }
        // in source order, as the body names them
        for &(span, node) in &body.refs {
            let symbol = if node.kind() == Kind::ShorthandPropertyAssignment {
                checker.get_shorthand_assignment_value_symbol(Some(node))
            } else {
                checker.get_symbol_at_location_exported(node)
            };
            let Some(mut symbol) = symbol else {
                continue;
            };
            // a target of the pattern itself is where the def is taken, not where it is handed over
            let inside_pattern = patterns
                .iter()
                .any(|pattern| pattern.start <= span.start && span.end <= pattern.end);
            if !inside_pattern && assigned.defs.contains(&symbol) {
                uncovered.push(Uncovered::AssignmentDestructuring);
            }
            if assigned.rests.contains(&symbol) {
                uncovered.push(Uncovered::RestElement);
            }
            if symbol.flags().intersects(SymbolFlags::Alias) {
                symbol = checker.get_aliased_symbol(symbol);
            }
            // a name bound by destructuring (`const { load } = api`) stands for the member it names: the declarations of that member
            let mut declarations = Vec::new();
            for declaration in symbol.declarations().to_vec() {
                if declaration.kind() == Kind::BindingElement {
                    // `...others`: the rest object holds the members the pattern did not name; any that is a def goes with it, and no edge says so
                    if Binding::expect(declaration).is_some_and(Binding::is_rest) {
                        let ty = checker.get_type_of_symbol(symbol);
                        if self.holds_defs(&mut checker, ty, style) {
                            uncovered.push(Uncovered::RestElement);
                        }
                    }
                    // `for (const { load } of xs)`: no initializer to read, so no member is followed (no edge), and the name is counted
                    if for_of_member(&mut checker, declaration)
                        .is_some_and(|property| self.holds_def(&mut checker, property, style))
                    {
                        uncovered.push(Uncovered::ForOfDestructuring);
                    }
                    declarations.extend(bound_member(&mut checker, declaration));
                } else {
                    declarations.push(declaration);
                }
            }
            // a signature with no body is no def to hand over: nothing to enter, and the place is counted once whatever number of declarations name it
            if declarations.iter().any(|d| is_signature_without_a_body(*d)) {
                signatures_passed += 1;
            }
            for declaration in declarations {
                if is_signature_without_a_body(declaration) {
                    continue;
                }
                // a name that holds an object literal (`const local = { traverse: () => {} }`, a nested `local.data`) hands over that literal's
                // function members, at the name
                if (is_variable_like(Some(declaration)) || ast::is_property_assignment(declaration))
                    && let Some(literal) = initializer_of(declaration)
                        .map(unwrap_expression)
                        .filter(|init| init.kind() == Kind::ObjectLiteralExpression)
                    && let Some(file_node) = ast::get_source_file_of_node(declaration)
                {
                    let file = File {
                        node: file_node,
                        _sem: PhantomData,
                        _one_thread: PhantomData,
                    };
                    if self.is_project_code(file)
                        && let Some(defs) = self.file_defs(file, style)
                    {
                        let mut carried = Vec::new();
                        self.functions_of_literal(file, &defs, literal, &mut carried);
                        for (held, _) in carried {
                            let handed = Handed {
                                func: held,
                                written: true,
                                at: Some(span),
                            };
                            if !found.contains(&handed) {
                                found.push(handed);
                            }
                        }
                    }
                }
                // a name that holds a call with a function written in it (`const record = wrap(function* () {})`) hands over that function, at the name
                if let Some(held) = self.wrapped_def_of_declaration(declaration, style) {
                    let handed = Handed {
                        func: held,
                        written: false,
                        at: Some(span),
                    };
                    if !found.contains(&handed) {
                        found.push(handed);
                    }
                }
                let (functions, classes) =
                    self.functions_of_declaration(&mut checker, declaration, style);
                for held in functions {
                    let handed = Handed {
                        func: held,
                        written: false,
                        at: Some(span),
                    };
                    // one edge for each place and def: the declarations of one symbol can name a def twice
                    if !found.contains(&handed) {
                        found.push(handed);
                    }
                }
                if classes > 0 {
                    uncovered.push(Uncovered::Class);
                }
            }
        }
        HandOvers {
            handed: found,
            uncovered,
            signatures_passed,
        }
    }

    /// The def the outline made of a function written inside the call that `declaration` holds (`Def::wrappers` not empty): `make` for the
    /// declaration of `make` in `const make = gen(function* () { … })`. A `VariableDeclaration`, `PropertyDeclaration` or `PropertyAssignment` with a
    /// name, in project code; the def is found by the span of that name, which is the def's `name_range`.
    ///
    /// Used on the hand-over path only (`handed_over`), and not inside `functions_of_declaration` on purpose: that function is also how the context
    /// layer values a name (`flow.rs` `expr_of` → `functions_named`) and reads a field (`field.rs`), and `callable_declarations`, which the callee path
    /// uses, is not changed either. A **call** of the name must not reach the def until W2 decides it (`09` §2.2, §2.3).
    fn wrapped_def_of_declaration<'p>(
        &'p self,
        declaration: P<Node>,
        style: MarkerStyle<'_>,
    ) -> Option<Func<'p>> {
        if !matches!(
            declaration.kind(),
            Kind::VariableDeclaration | Kind::PropertyDeclaration | Kind::PropertyAssignment
        ) {
            return None;
        }
        let name = declaration.name()?;
        let file = File {
            node: ast::get_source_file_of_node(declaration)?,
            _sem: PhantomData,
            _one_thread: PhantomData,
        };
        if !self.is_project_code(file) {
            return None;
        }
        let defs = self.file_defs(file, style)?;
        let def = defs.wrapped_def_named_at(own_span(file.node.text(), name))?;
        let held = Func::def(file, def);
        self.is_function_with_body(held, style).then_some(held)
    }

    /// The defs a **name** holds when its declarations are the holders of wrapped defs and the row of every wrapping call says the name is the function
    /// (`docs/03-typescript/14-stubs/07-w2-links-by-name.md` §2). The symbol is found as `functions_named` finds it. Every declaration of the symbol must be
    /// the holder of a wrapped def (`wrapped_def_of_declaration`), or the answer is empty: an answer is never part guessed. The rule is asked once for each
    /// holder (`wrapped_rule`).
    ///
    /// `not_outermost` is true when a wrapping call is not the whole value of the holder (`.bind(null)` after it, a call of its result): the caller counts the
    /// site (`wrapped_call_not_outermost`).
    pub(super) fn wrapped_named<'p>(
        &'p self,
        checker: &mut Checker,
        node: P<Node>,
        style: MarkerStyle<'_>,
    ) -> WrappedName<'p> {
        let none = WrappedName {
            defs: Vec::new(),
            not_outermost: false,
        };
        let symbol = if node.kind() == Kind::ShorthandPropertyAssignment {
            checker.get_shorthand_assignment_value_symbol(Some(node))
        } else {
            checker.get_symbol_at_location_exported(node)
        };
        let Some(mut symbol) = symbol else {
            return none;
        };
        if symbol.flags().intersects(SymbolFlags::Alias) {
            symbol = checker.get_aliased_symbol(symbol);
        }
        let mut defs = Vec::new();
        for declaration in symbol.declarations().to_vec() {
            let Some(def) = self.wrapped_def_of_declaration(declaration, style) else {
                return none;
            };
            match self.held_by(checker, declaration, def, style) {
                Held::Is => {
                    if !defs.contains(&def) {
                        defs.push(def);
                    }
                }
                Held::Not => return none,
                Held::NotOutermost => {
                    return WrappedName {
                        not_outermost: true,
                        ..none
                    };
                }
            }
        }
        WrappedName {
            defs,
            not_outermost: false,
        }
    }

    /// What the rule says of one holder: the answer of `wrapped_rule` when it was asked before, else the walk of `wrapping_calls` and the row of each call.
    fn held_by(
        &self,
        checker: &mut Checker,
        holder: P<Node>,
        def: Func<'_>,
        style: MarkerStyle<'_>,
    ) -> Held {
        // 🦀 the `borrow()` guard lives to the end of the statement it is in, and `copied` leaves a plain `Held` (it is `Copy`), so no borrow is held while the
        // checker is asked below, where `borrow_mut` must be free.
        if let Some(held) = self.wrapped_rule.borrow().get(&holder).copied() {
            return held;
        }
        let held = self.ask_the_rows(checker, holder, def, style);
        self.wrapped_rule.borrow_mut().insert(holder, held);
        held
    }

    fn ask_the_rows(
        &self,
        checker: &mut Checker,
        holder: P<Node>,
        def: Func<'_>,
        style: MarkerStyle<'_>,
    ) -> Held {
        let Some(function) = self.node_of(def, style) else {
            return Held::Not;
        };
        let Some(calls) = wrapping_calls(function, holder) else {
            return Held::NotOutermost;
        };
        debug_assert_eq!(
            Some(calls.len()),
            self.wrappers_of(def, style),
            "the calls met on the way up are the def's wrappers"
        );
        let all_say_so = calls.into_iter().all(|call| {
            self.row_at(checker, call)
                .is_ok_and(|row| self.says_it_is_the_function(row))
        });
        if all_say_so { Held::Is } else { Held::Not }
    }

    /// How many wrappers the outline gave `def`.
    pub(super) fn wrappers_of(&self, def: Func<'_>, style: MarkerStyle<'_>) -> Option<usize> {
        let defs = self.file_defs(def.file, style)?;
        Some(defs.outline.defs.get(def.outline_index()?)?.wrappers.len())
    }

    /// Whether a member of `ty` is a project function with a body.
    fn holds_defs(&self, checker: &mut Checker, ty: P<Type>, style: MarkerStyle<'_>) -> bool {
        let properties = checker.get_properties_of_type_exported(ty).to_vec();
        properties
            .into_iter()
            .any(|property| self.holds_def(checker, property, style))
    }

    /// Whether the property `property` is a project function with a body: its declarations, mapped as a call maps them.
    fn holds_def(
        &self,
        checker: &mut Checker,
        property: P<Symbol>,
        style: MarkerStyle<'_>,
    ) -> bool {
        property
            .declarations()
            .to_vec()
            .into_iter()
            .any(|declaration| {
                !self
                    .functions_of_declaration(checker, declaration, style)
                    .0
                    .is_empty()
            })
    }

    /// The variables that the object pattern `left` (the left of `=`) assigns a def of its value to: `load` in `({ load } = api)` and `({ load: go } = api)`,
    /// `run` in `({ inner: { run } } = deep)`, where the member of `ty` that the key names is a project function. A key that is not a name, a member the type
    /// does not have and a target that is not a variable are not followed.
    fn assigned_defs(
        &self,
        checker: &mut Checker,
        left: P<Node>,
        ty: P<Type>,
        style: MarkerStyle<'_>,
        out: &mut Assigned,
    ) {
        for &member in properties_of(left) {
            // `...others`: the rest object holds the members of the value that the pattern did not name
            if member.kind() == Kind::SpreadAssignment {
                // a computed key names no property we can look up: it is left out (the engine's `text` panics on it)
                let named: Vec<&str> = properties_of(left)
                    .iter()
                    .filter(|sibling| sibling.kind() != Kind::SpreadAssignment)
                    .filter_map(|sibling| sibling.name())
                    .filter_map(NameToken::cast)
                    .map(NameToken::value)
                    .collect();
                let left_over = checker
                    .get_properties_of_type_exported(ty)
                    .to_vec()
                    .into_iter()
                    .filter(|property| !named.contains(&property.name()))
                    .any(|property| self.holds_def(checker, property, style));
                if left_over
                    && let Some(target) = expression_of(member).map(unwrap_expression)
                    && let Some(variable) = checker.get_symbol_at_location_exported(target)
                {
                    out.rests.push(variable);
                }
                continue;
            }
            let Some(key) = member
                .name()
                .filter(|name| ast::is_identifier(*name) || ast::is_string_literal_like(*name))
            else {
                continue;
            };
            let (target, nested) = match member.kind() {
                Kind::ShorthandPropertyAssignment => (None, None),
                Kind::PropertyAssignment => {
                    let value = initializer_of(member).map(unwrap_expression);
                    match value {
                        Some(value) if value.kind() == Kind::ObjectLiteralExpression => {
                            (None, Some(value))
                        }
                        Some(value) => (Some(value), None),
                        None => continue,
                    }
                }
                _ => continue,
            };
            let Some(property) = NameToken::expect(key)
                .and_then(|key| checker.get_property_of_type_exported(ty, key.value()))
            else {
                continue;
            };
            if let Some(nested) = nested {
                let inner = checker.get_type_of_symbol(property);
                self.assigned_defs(checker, nested, inner, style, out);
                continue;
            }
            if !self.holds_def(checker, property, style) {
                continue;
            }
            let variable = match target {
                None => checker.get_shorthand_assignment_value_symbol(Some(member)),
                Some(target) => checker.get_symbol_at_location_exported(target),
            };
            if let Some(variable) = variable {
                out.defs.push(variable);
            }
        }
    }

    /// The project functions with a body that `node` (a name, an access, a shorthand property) names, and how many project classes: the symbol's
    /// declarations, mapped as a call maps them (`callable_declarations`), kept if they are defs of the project.
    pub(super) fn functions_named<'p>(
        &'p self,
        checker: &mut Checker,
        node: P<Node>,
        style: MarkerStyle<'_>,
    ) -> (Vec<Func<'p>>, usize) {
        let symbol = if node.kind() == Kind::ShorthandPropertyAssignment {
            checker.get_shorthand_assignment_value_symbol(Some(node))
        } else {
            checker.get_symbol_at_location_exported(node)
        };
        let Some(mut symbol) = symbol else {
            return (Vec::new(), 0);
        };
        if symbol.flags().intersects(SymbolFlags::Alias) {
            symbol = checker.get_aliased_symbol(symbol);
        }
        let mut functions = Vec::new();
        let mut classes = 0;
        for declaration in symbol.declarations().to_vec() {
            let (found, class_count) = self.functions_of_declaration(checker, declaration, style);
            functions.extend(found);
            classes += class_count;
        }
        (functions, classes)
    }

    /// The project classes a name stands for when its symbol is a class itself, not a variable that holds one (TC4 step 7). The symbol is found as
    /// `functions_named` finds it; each of its **own** declarations that is a class declaration or a class expression of the project and a def of kind class
    /// is one. It does not go through `callable_declarations`: a variable's initializer must not count (`let C = class X {}` is a variable, read as one).
    pub(super) fn classes_named<'p>(
        &'p self,
        checker: &mut Checker,
        node: P<Node>,
        style: MarkerStyle<'_>,
    ) -> Vec<Func<'p>> {
        let symbol = if node.kind() == Kind::ShorthandPropertyAssignment {
            checker.get_shorthand_assignment_value_symbol(Some(node))
        } else {
            checker.get_symbol_at_location_exported(node)
        };
        let Some(mut symbol) = symbol else {
            return Vec::new();
        };
        if symbol.flags().intersects(SymbolFlags::Alias) {
            symbol = checker.get_aliased_symbol(symbol);
        }
        let mut classes = Vec::new();
        for &declaration in symbol.declarations() {
            if !matches!(
                declaration.kind(),
                Kind::ClassDeclaration | Kind::ClassExpression
            ) {
                continue;
            }
            let Some(file_node) = ast::get_source_file_of_node(declaration) else {
                continue;
            };
            let file = File {
                node: file_node,
                _sem: PhantomData,
                _one_thread: PhantomData,
            };
            if !self.is_project_code(file) {
                continue;
            }
            let Some(defs) = self.file_defs(file, style) else {
                continue;
            };
            let Some(&def) = defs.def_of.get(&declaration) else {
                continue;
            };
            if defs.outline.defs[def].kind == DefKind::Class {
                classes.push(Func::def(file, def));
            }
        }
        classes
    }

    /// What one declaration is, as something a call would enter: the project functions with a body, and the number of project classes.
    pub(super) fn functions_of_declaration<'p>(
        &'p self,
        checker: &mut Checker,
        declaration: P<Node>,
        style: MarkerStyle<'_>,
    ) -> (Vec<Func<'p>>, usize) {
        let mut functions = Vec::new();
        let mut classes = 0;
        for target in callable_declarations(checker, declaration) {
            let Some(file_node) = ast::get_source_file_of_node(target) else {
                continue;
            };
            let file = File {
                node: file_node,
                _sem: PhantomData,
                _one_thread: PhantomData,
            };
            if !self.is_project_code(file) {
                continue;
            }
            let Some(defs) = self.file_defs(file, style) else {
                continue;
            };
            let Some(&def) = defs.def_of.get(&target) else {
                continue;
            };
            let held = Func::def(file, def);
            if self.is_function_with_body(held, style) {
                functions.push(held);
            } else if defs.outline.defs[def].kind == DefKind::Class {
                classes += 1;
            }
        }
        (functions, classes)
    }

    /// The function members of an object literal that are defs, through nested literals, each with the span of its key: a method, an arrow or a function
    /// expression held by a property (a def by D21's rule, or not: `def_of` says). A getter, a setter, a shorthand property (named in the literal, so a
    /// hand-over of its own where the literal is written) and a computed key are not looked at.
    fn functions_of_literal<'p>(
        &'p self,
        file: File<'p>,
        defs: &FileDefs,
        literal: P<Node>,
        out: &mut Vec<(Func<'p>, Span)>,
    ) {
        let text = file.node.text();
        for &member in properties_of(literal) {
            let key = member.name().map(|name| own_span(text, name));
            match member.kind() {
                Kind::MethodDeclaration => {
                    if let (Some(&def), Some(key)) = (defs.def_of.get(&member), key) {
                        out.push((Func::def(file, def), key));
                    }
                }
                Kind::PropertyAssignment => {
                    let Some(value) = initializer_of(member).map(unwrap_expression) else {
                        continue;
                    };
                    if value.kind() == Kind::ObjectLiteralExpression {
                        self.functions_of_literal(file, defs, value, out);
                    } else if let (Some(&def), Some(key)) = (defs.def_of.get(&value), key) {
                        out.push((Func::def(file, def), key));
                    }
                }
                _ => {}
            }
        }
    }

    /// A def that is a function written with a body: a function declaration, a function expression, an arrow, a method. Not a class, an accessor,
    /// a constructor, or a signature (an interface's method, an ambient `declare function`: nothing to walk).
    fn is_function_with_body(&self, func: Func<'_>, style: MarkerStyle<'_>) -> bool {
        self.node_of(func, style).is_some_and(|node| {
            matches!(
                node.kind(),
                Kind::FunctionDeclaration
                    | Kind::FunctionExpression
                    | Kind::ArrowFunction
                    | Kind::MethodDeclaration
            ) && node.body().is_some()
        })
    }
}

/// What the rule of `07-w2-links-by-name.md` §2 says of one holder declaration.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Held {
    /// Every wrapping call is the whole value on the way up, and the row of each says the name is the function.
    Is,
    /// Some row says otherwise, or has no sentence about it.
    Not,
    /// Some wrapping call is not the holder's whole value (§2.2).
    NotOutermost,
}

/// What `Sem::wrapped_named` found.
pub(super) struct WrappedName<'p> {
    /// The wrapped defs the name holds; empty when the rule does not apply.
    pub(super) defs: Vec<Func<'p>>,
    /// A wrapping call is not the outermost one of its holder: the site is counted `wrapped_call_not_outermost`.
    pub(super) not_outermost: bool,
}

/// The calls that carry `function` up (07 §2.2), innermost first, and the node the walk stopped at. The function is the first argument of a call; that call
/// is the first argument of another (a wrapper inside a wrapper, D88), and so on; the walk stops at the first node that is not such a call's parent. No
/// calls is a function that no call carries. The stopping node is the holder's declaration when the calls are the whole value of a holder; anything else (the
/// object of a `.bind`, the callee of a further call) means the name holds something no wrapper returned. One walk for the rule (`wrapping_calls`) and for
/// `fits` (`Sem::fits`).
pub(super) fn carrying_calls(function: P<Node>) -> (Vec<P<Node>>, Option<P<Node>>) {
    let mut calls = Vec::new();
    let mut at = function;
    while let Some(call) = at
        .parent()
        .filter(|call| call.kind() == Kind::CallExpression)
        .filter(|call| arguments_of(*call).first() == Some(&at))
    {
        calls.push(call);
        at = call;
    }
    (calls, at.parent())
}

/// The calls that carry `function` up to `holder` (07 §2.2), innermost first: the walk of `carrying_calls` must stop at `holder`, and the last call must be
/// the whole initializer of `holder`. `None` when anything else is met: the name then holds something no wrapper returned.
pub(super) fn wrapping_calls(function: P<Node>, holder: P<Node>) -> Option<Vec<P<Node>>> {
    let (calls, stop) = carrying_calls(function);
    let last = *calls.last()?;
    (stop? == holder && initializer_of(holder) == Some(last)).then_some(calls)
}

/// The member a destructured name stands for: `load` in `const { load } = api` is `api`'s `load`, `inner` in `const { a: { inner } } = api` is the `inner` of
/// `api.a`. The property is looked up on the type of the initializer, so a member the type does not have (an index signature, a rest element, a computed key,
/// an array pattern, a parameter with no initializer) gives nothing: those are not followed.
fn bound_symbol(checker: &mut Checker, element: P<Node>) -> Option<P<Symbol>> {
    let mut keys = Vec::new();
    let mut at = element;
    // from the element up through its patterns to the variable that is initialized
    let initializer = loop {
        let pattern = at.parent()?;
        if pattern.kind() != Kind::ObjectBindingPattern
            || Binding::expect(at).is_none_or(Binding::is_rest)
        {
            return None;
        }
        let key = at.property_name().or(at.name())?;
        if !(ast::is_identifier(key) || ast::is_string_literal_like(key)) {
            return None;
        }
        keys.push(NameToken::expect(key)?.value().to_string());
        let holder = pattern.parent()?;
        match holder.kind() {
            Kind::BindingElement => at = holder,
            Kind::VariableDeclaration => break initializer_of(holder)?,
            _ => return None,
        }
    };
    let mut ty = checker.get_type_at_location(initializer);
    let mut property = None;
    for key in keys.iter().rev() {
        let found = checker.get_property_of_type_exported(ty, key)?;
        ty = checker.get_type_of_symbol(found);
        property = Some(found);
    }
    property
}

/// The declarations of the member a destructured name stands for (`bound_symbol`).
fn bound_member(checker: &mut Checker, element: P<Node>) -> Vec<P<Node>> {
    bound_symbol(checker, element).map_or_else(Vec::new, |symbol| symbol.declarations().to_vec())
}

/// The member a name of a `for (const { load } of xs)` pattern stands for, looked up on the type of the pattern (the element type of `xs`). It exists to be
/// **counted**: following it would be an edge, and a `for … of` is not followed yet (`Uncovered::ForOfDestructuring`). `None` for a rest element, a computed key, a
/// pattern that is not the declaration of a `for … of` and a member the type does not have.
fn for_of_member(checker: &mut Checker, element: P<Node>) -> Option<P<Symbol>> {
    let mut keys = Vec::new();
    let mut at = element;
    let root = loop {
        let pattern = at.parent()?;
        if pattern.kind() != Kind::ObjectBindingPattern
            || Binding::expect(at).is_none_or(Binding::is_rest)
        {
            return None;
        }
        let key = at.property_name().or(at.name())?;
        if !(ast::is_identifier(key) || ast::is_string_literal_like(key)) {
            return None;
        }
        keys.push(NameToken::expect(key)?.value().to_string());
        let holder = pattern.parent()?;
        match holder.kind() {
            Kind::BindingElement => at = holder,
            Kind::VariableDeclaration => {
                // the declaration of a `for … of`: it has no initializer, and the other declarations with none (`for … in`, `catch`) give a string or `any`
                let list = holder.parent()?;
                if list.parent()?.kind() != Kind::ForOfStatement {
                    return None;
                }
                break pattern;
            }
            _ => return None,
        }
    };
    let mut ty = checker.get_type_at_location(root);
    let mut property = None;
    for key in keys.iter().rev() {
        let found = checker.get_property_of_type_exported(ty, key)?;
        ty = checker.get_type_of_symbol(found);
        property = Some(found);
    }
    property
}

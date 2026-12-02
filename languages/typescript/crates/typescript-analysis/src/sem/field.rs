//! What a class field holds (TC5 step 4c, D75, `09-tc5` §9 "Step 4c" and "4c, corrected at the review"): `Sem::field_functions`.
//!
//! A field with a function as its initializer (`write = () => {}`) can be written by a subclass's initializer or in a constructor (`this.write = real`). The
//! functions it holds once the constructors of the class chain have run are `last`; those it can hold at any point of a construction are `all` (read by
//! `walk::gives` alone). The value stays open (D60): other code may write the field, and it is not searched for.

use std::sync::Arc;

use tsrs_ast::SymbolFlags;

use super::collect::unwrap_expression;
use super::flow::{library_bind, wrapped};
use super::view::{
    Binary, CallOrNew, Conditional, ElementAccess, NameToken, expression_of, initializer_of,
    members_of, parameters_of, statements_of,
};
use super::*;
use crate::flow::{DefId, FieldFunctions, MemberOf};

/// What an expression gives to a field it is written to (`Sem::given`).
struct Given {
    /// The project functions it gives; what the layer cannot follow gives nothing, and the other parts still count.
    functions: Vec<DefId>,
    /// Evaluating it runs nothing that can use the field: a name, a function, `this.k`, a `bind`, a `?:` / `??` / `||` / `&&` of these.
    inert: bool,
    /// Every part of it gave its functions: an arrow or a function expression whose def was found, a name or an access that named at least one function,
    /// a `?:` / `??` / `||` whose two parts were followed, an `&&` whose right side was, `Function.prototype.bind` of what was followed.
    followed: bool,
}

impl Sem {
    /// The functions the field `name` of instances of `class` holds: `None` when `name` is not a non-static class property whose initializer is a def
    /// (`Sem::member_of_class` says `Field`).
    ///
    /// The chain starts at the furthest class of `bases` that declares a non-static member `name` (any kind) and ends at `class`. `last` and `all` start
    /// empty, and while no field was seen a class with a **method** `name` sets both to that method. Then per class, in order: its property initializers in
    /// source order (a non-static property `name` with a function initializer is a write of that def; any initializer that is not a function counts as a use of
    /// the field), its constructor's parameters (a use in one is a use before every statement), its body. A write `this.<name> = e` (or `this["<name>"]`, with
    /// wrappers removed around the target and around `this`) gives the functions of `e` (`given`); a **certain** write makes `last` those functions (maybe none),
    /// any other write (`&&=`, `||=`, `??=` too) adds them. `all` is every write's functions.
    ///
    /// A write is certain when it is a plain `=` that is an expression statement directly in the constructor's block, no `return` is before it (outside nested
    /// functions), its right side is inert, and nothing has used the field before it (`uses_field`). Kept per program per `(class, name)`.
    pub(crate) fn field_functions(
        &self,
        class: DefId,
        name: &str,
        style: MarkerStyle<'_>,
    ) -> Option<Arc<FieldFunctions>> {
        let key = (class, Box::<str>::from(name));
        if let Some(found) = self.flows.fields.borrow().get(&key) {
            return found.clone();
        }
        let found = self
            .field_functions_unkept(class, name, style)
            .map(Arc::new);
        self.flows.fields.borrow_mut().insert(key, found.clone());
        found
    }

    fn field_functions_unkept(
        &self,
        class: DefId,
        name: &str,
        style: MarkerStyle<'_>,
    ) -> Option<FieldFunctions> {
        // asked before a checker is held: `member_of_class` and `bases` take their own
        let MemberOf::Field(_) = self.member_of_class(class, name, style) else {
            return None;
        };
        let bases = self.bases(class, style);
        let furthest = bases
            .iter()
            .rposition(|base| self.declares(*base, name, style))?;
        let chain: Vec<DefId> = bases[..=furthest].iter().rev().copied().collect();

        let _scope = self.region.enter();
        let mut checker = self.checker()?;
        let (mut last, mut all): (Vec<DefId>, Vec<DefId>) = (Vec::new(), Vec::new());
        // `last` may hold a function the layer did not follow
        let mut unfollowed = false;
        let mut field_seen = false;
        // whether anything that ran before the point being read can have used the field
        let mut used = false;
        for &class in &chain {
            let class = self.func(class)?;
            let class_node = self.node_of(class, style)?;
            let defs = self.file_defs(class.file, style)?;
            let own = |node: P<Node>| {
                defs.def_of
                    .get(&node)
                    .map(|&index| self.def_id(Func::def(class.file, index)))
            };
            let members: Vec<P<Node>> = members_of(class_node)
                .iter()
                .copied()
                .filter(|&member| !ast::is_static(member))
                .collect();
            if !field_seen
                && let Some(method) = members.iter().find(|&&member| {
                    member.kind() == Kind::MethodDeclaration
                        && member.body().is_some()
                        && member.name().is_some_and(|n| name_is(n, name))
                })
                && let Some(def) = own(*method)
            {
                last = vec![def];
                all = vec![def];
                unfollowed = false;
            }
            for &member in &members {
                if member.kind() != Kind::PropertyDeclaration {
                    continue;
                }
                let initializer = initializer_of(member);
                let function = initializer
                    .map(unwrap_expression)
                    .filter(|node| is_function(*node));
                if member.name().is_some_and(|n| name_is(n, name)) {
                    field_seen = true;
                    if let Some(function) = function {
                        let given: Vec<DefId> = own(function).into_iter().collect();
                        // a function whose def is not found is not followed
                        let followed = !given.is_empty();
                        if used {
                            last.extend(&given);
                            unfollowed |= !followed;
                        } else {
                            last = given.clone();
                            unfollowed = !followed;
                        }
                        all.extend(given);
                    }
                }
                if let Some(initializer) = initializer
                    && function.is_none()
                {
                    used |= self.uses_field(&mut checker, initializer, style);
                }
            }
            let Some(constructor) = self
                .constructor_of(class, style)
                .and_then(|constructor| self.node_of(constructor, style))
            else {
                continue;
            };
            for &parameter in parameters_of(constructor) {
                used |= self.uses_field(&mut checker, parameter, style);
            }
            let Some(body) = constructor.body() else {
                continue;
            };
            let mut returned = false;
            for &statement in statements_of(body) {
                for write in writes_in(statement, name) {
                    let given = self.given(&mut checker, write.value, style);
                    let certain = write.certain && !used && !returned && given.inert;
                    if certain {
                        last = given.functions.clone();
                        unfollowed = !given.followed;
                    } else {
                        last.extend(&given.functions);
                        unfollowed |= !given.followed;
                    }
                    all.extend(given.functions);
                }
                returned |= has_return(statement);
                used |= self.uses_field(&mut checker, statement, style);
            }
        }
        let sorted = |mut ids: Vec<DefId>| -> Box<[DefId]> {
            ids.sort();
            ids.dedup();
            ids.into()
        };
        Some(FieldFunctions {
            last: sorted(last),
            all: sorted(all),
            unfollowed,
        })
    }

    /// Whether the class declares a non-static member called `name`, of any kind.
    fn declares(&self, class: DefId, name: &str, style: MarkerStyle<'_>) -> bool {
        self.func(class)
            .and_then(|class| self.node_of(class, style))
            .is_some_and(|node| {
                members_of(node).iter().any(|&member| {
                    !ast::is_static(member)
                        && matches!(
                            member.kind(),
                            Kind::PropertyDeclaration
                                | Kind::MethodDeclaration
                                | Kind::GetAccessor
                                | Kind::SetAccessor
                        )
                        && member.name().is_some_and(|n| name_is(n, name))
                })
            })
    }

    /// The class whose non-static property `init` is the initializer of; `None` when it is not one.
    pub(crate) fn declaring_class(&self, init: DefId, style: MarkerStyle<'_>) -> Option<DefId> {
        let func = self.func(init)?;
        let node = self.node_of(func, style)?;
        let property = wrapped(node).parent()?;
        if property.kind() != Kind::PropertyDeclaration || ast::is_static(property) {
            return None;
        }
        let class = property.parent()?;
        let defs = self.file_defs(func.file, style)?;
        let &index = defs.def_of.get(&class)?;
        Some(self.def_id(Func::def(func.file, index)))
    }

    /// What the expression `node` gives to a field it is written to (`field_functions`), wrappers removed first. A part the layer cannot follow gives
    /// nothing; the other parts still count.
    fn given(&self, checker: &mut Checker, node: P<Node>, style: MarkerStyle<'_>) -> Given {
        let node = unwrap_expression(node);
        match node.kind() {
            Kind::ArrowFunction | Kind::FunctionExpression => {
                let functions: Vec<DefId> = self.def_of_function(node, style).into_iter().collect();
                Given {
                    followed: !functions.is_empty(),
                    functions,
                    inert: true,
                }
            }
            Kind::Identifier => {
                let functions = self.named(checker, node, style);
                Given {
                    followed: !functions.is_empty(),
                    functions,
                    inert: true,
                }
            }
            Kind::PropertyAccessExpression => {
                let functions = self.named(checker, node, style);
                Given {
                    followed: !functions.is_empty(),
                    functions,
                    inert: self.is_inert_access(checker, node),
                }
            }
            Kind::ConditionalExpression => match Conditional::expect(node) {
                Some(conditional) => {
                    let mut given = self.given(checker, conditional.when_true(), style);
                    let other = self.given(checker, conditional.when_false(), style);
                    given.functions.extend(other.functions);
                    given.inert =
                        given.inert && other.inert && !mentions_this(conditional.condition());
                    given.followed = given.followed && other.followed;
                    given
                }
                None => self.other_expression(checker, node, style),
            },
            Kind::BinaryExpression => match Binary::cast(node) {
                Some(binary)
                    if matches!(
                        binary.operator(),
                        Kind::QuestionQuestionToken
                            | Kind::BarBarToken
                            | Kind::AmpersandAmpersandToken
                    ) =>
                {
                    let left = self.given(checker, binary.left(), style);
                    let mut right = self.given(checker, binary.right(), style);
                    // `a && b` is `b` when it is anything: `a`'s functions are not what the field holds
                    if binary.operator() != Kind::AmpersandAmpersandToken {
                        right.functions.extend(left.functions);
                        right.followed = right.followed && left.followed;
                    }
                    right.inert = right.inert && left.inert;
                    right
                }
                _ => self.other_expression(checker, node, style),
            },
            // `e.bind(…)` of `Function.prototype.bind` gives what `e` gives; its arguments run when the write does, so each must be inert, a bare `this` allowed
            Kind::CallExpression => match library_bind(self, checker, node) {
                Some(function) => {
                    let mut given = self.given(checker, function, style);
                    let arguments = CallOrNew::cast(node).map_or(&[][..], CallOrNew::arguments);
                    given.inert = given.inert
                        && arguments.iter().all(|&argument| {
                            unwrap_expression(argument).kind() == Kind::ThisKeyword
                                || self.given(checker, argument, style).inert
                        });
                    given
                }
                None => self.other_expression(checker, node, style),
            },
            _ => self.other_expression(checker, node, style),
        }
    }

    /// An expression the layer does not follow: nothing, inert exactly when it holds no use of the field.
    fn other_expression(
        &self,
        checker: &mut Checker,
        node: P<Node>,
        style: MarkerStyle<'_>,
    ) -> Given {
        Given {
            functions: Vec::new(),
            inert: !self.uses_field(checker, node, style),
            followed: false,
        }
    }

    /// The def a function expression or an arrow is, when it is one of the outline.
    fn def_of_function(&self, node: P<Node>, style: MarkerStyle<'_>) -> Option<DefId> {
        let file = File {
            node: ast::get_source_file_of_node(node)?,
            _sem: PhantomData,
            _one_thread: PhantomData,
        };
        let defs = self.file_defs(file, style)?;
        let &index = defs.def_of.get(&node)?;
        Some(self.def_id(Func::def(file, index)))
    }

    /// The project functions a name or an access names, as a call maps them; none when it names a class too.
    fn named(&self, checker: &mut Checker, node: P<Node>, style: MarkerStyle<'_>) -> Vec<DefId> {
        let (functions, classes) = self.functions_named(checker, node, style);
        if classes > 0 {
            return Vec::new();
        }
        functions
            .into_iter()
            .map(|function| self.def_id(function))
            .collect()
    }

    /// An access whose object is a name, `this`, or such an access, with no accessor among its links (reading it runs nothing).
    fn is_inert_access(&self, checker: &mut Checker, access: P<Node>) -> bool {
        let mut at = access;
        loop {
            if at
                .name()
                .is_some_and(|name| self.is_accessor(checker, name))
            {
                return false;
            }
            let Some(object) = expression_of(at).map(unwrap_expression) else {
                return false;
            };
            match object.kind() {
                Kind::Identifier | Kind::ThisKeyword => return true,
                Kind::PropertyAccessExpression => at = object,
                _ => return false,
            }
        }
    }

    /// Whether the property named by `name` is an accessor: the symbol's flags (a setter runs when it is assigned, a getter when it is read).
    fn is_accessor(&self, checker: &mut Checker, name: P<Node>) -> bool {
        checker
            .get_symbol_at_location_exported(name)
            .is_some_and(|symbol| symbol.flags().intersects(SymbolFlags::Accessor))
    }

    /// Whether running `root` can use the field: it holds a `this`, or a `super` that is not the callee of a call, except (i) an expression statement that is a
    /// plain `=` to `this.k` / `this["k"]` whose right side is inert and whose `k` is not an accessor, and (ii) the `this` of an assignment's target, unless `k` is
    /// an accessor. Functions inside are entered: they may be called.
    fn uses_field(&self, checker: &mut Checker, root: P<Node>, style: MarkerStyle<'_>) -> bool {
        let mut pending = vec![root];
        while let Some(node) = pending.pop() {
            match node.kind() {
                Kind::ExpressionStatement if self.is_inert_assignment(checker, node, style) => {
                    continue;
                }
                Kind::ThisKeyword if !self.is_target_this(checker, node) => return true,
                Kind::SuperKeyword if !is_callee_of_call(node) => return true,
                _ => {}
            }
            node.for_each_child(&mut |child| {
                pending.push(child);
                false
            });
        }
        false
    }

    /// An expression statement `this.k = e` (plain `=`) with `e` inert and `k` not an accessor.
    fn is_inert_assignment(
        &self,
        checker: &mut Checker,
        statement: P<Node>,
        style: MarkerStyle<'_>,
    ) -> bool {
        let mut child = None;
        statement.for_each_child(&mut |node| {
            child.get_or_insert(node);
            false
        });
        let Some(binary) = child.and_then(Binary::cast) else {
            return false;
        };
        binary.operator() == Kind::EqualsToken
            && this_target(binary.left()).is_some_and(|name| !self.is_accessor(checker, name))
            && self.given(checker, binary.right(), style).inert
    }

    /// The `this` of `this.k = …` (wrappers removed around it and around the target), `k` not an accessor.
    fn is_target_this(&self, checker: &mut Checker, this: P<Node>) -> bool {
        let top = wrapped(this);
        let Some(access) = top.parent() else {
            return false;
        };
        if !matches!(
            access.kind(),
            Kind::PropertyAccessExpression | Kind::ElementAccessExpression
        ) || expression_of(access) != Some(top)
        {
            return false;
        }
        let target = wrapped(access);
        let assigned = target
            .parent()
            .and_then(Binary::cast)
            .is_some_and(|binary| {
                binary.operator() == Kind::EqualsToken && binary.left() == target
            });
        assigned && this_target(target).is_some_and(|name| !self.is_accessor(checker, name))
    }
}

/// One write `this.<name> = value` (or a logical assignment) found in a statement.
struct FieldWrite {
    value: P<Node>,
    /// A plain `=` that is the whole expression of the statement, which is directly in the constructor's block: the part of "certain" the shape decides.
    certain: bool,
}

/// The writes of `this.<name>` under `statement` (a statement directly in a constructor's block), in source order. A nested function, method, accessor or class
/// has a `this` of its own, so it is not entered; an arrow is, and its write is not certain.
fn writes_in(statement: P<Node>, name: &str) -> Vec<FieldWrite> {
    let mut found = Vec::new();
    let mut pending = vec![statement];
    while let Some(node) = pending.pop() {
        if has_a_this_of_its_own(node) {
            continue;
        }
        if let Some(binary) = Binary::cast(node)
            && matches!(
                binary.operator(),
                Kind::EqualsToken
                    | Kind::AmpersandAmpersandEqualsToken
                    | Kind::BarBarEqualsToken
                    | Kind::QuestionQuestionEqualsToken
            )
            && this_target(binary.left()).is_some_and(|target| name_is(target, name))
        {
            // the statement's one child expression is the assignment: its parent is the statement
            let direct = binary.operator() == Kind::EqualsToken
                && statement.kind() == Kind::ExpressionStatement
                && node.parent() == Some(statement)
                && statement
                    .parent()
                    .is_some_and(|parent| parent.kind() == Kind::Block);
            found.push(FieldWrite {
                value: binary.right(),
                certain: direct,
            });
        }
        let mut children = Vec::new();
        node.for_each_child(&mut |child| {
            children.push(child);
            false
        });
        pending.extend(children.into_iter().rev());
    }
    found
}

/// The name of `this.k` or `this["k"]`, wrappers removed around the target and around `this` (`(this as any).k`): the identifier or the string literal.
fn this_target(target: P<Node>) -> Option<P<Node>> {
    let target = unwrap_expression(target);
    let (object, name) = match target.kind() {
        Kind::PropertyAccessExpression => (expression_of(target)?, target.name()?),
        Kind::ElementAccessExpression => {
            let key = ElementAccess::cast(target)?.argument();
            if !matches!(
                key.kind(),
                Kind::StringLiteral | Kind::NoSubstitutionTemplateLiteral
            ) {
                return None;
            }
            (expression_of(target)?, key)
        }
        _ => return None,
    };
    (unwrap_expression(object).kind() == Kind::ThisKeyword).then_some(name)
}

/// Whether the name node (an identifier or a string literal) spells `name`.
fn name_is(node: P<Node>, name: &str) -> bool {
    matches!(
        node.kind(),
        Kind::Identifier | Kind::StringLiteral | Kind::NoSubstitutionTemplateLiteral
    ) && NameToken::cast(node).is_some_and(|token| token.value() == name)
}

/// An arrow or a function expression.
fn is_function(node: P<Node>) -> bool {
    matches!(node.kind(), Kind::ArrowFunction | Kind::FunctionExpression)
}

/// A node whose `this` is not the constructor's: a function, a method, an accessor, a class.
fn has_a_this_of_its_own(node: P<Node>) -> bool {
    matches!(
        node.kind(),
        Kind::FunctionDeclaration
            | Kind::FunctionExpression
            | Kind::MethodDeclaration
            | Kind::GetAccessor
            | Kind::SetAccessor
            | Kind::Constructor
            | Kind::ClassDeclaration
            | Kind::ClassExpression
            | Kind::ClassStaticBlockDeclaration
    )
}

/// Whether `node` is the callee of a call (`super(…)`).
fn is_callee_of_call(node: P<Node>) -> bool {
    node.parent().is_some_and(|parent| {
        parent.kind() == Kind::CallExpression && expression_of(parent) == Some(node)
    })
}

/// Whether a `this` is anywhere under `node`, with no exception: a condition is read as it stands.
fn mentions_this(node: P<Node>) -> bool {
    let mut pending = vec![node];
    while let Some(node) = pending.pop() {
        if node.kind() == Kind::ThisKeyword
            || (node.kind() == Kind::SuperKeyword && !is_callee_of_call(node))
        {
            return true;
        }
        node.for_each_child(&mut |child| {
            pending.push(child);
            false
        });
    }
    false
}

/// Whether a `return` is under `statement`, outside nested functions.
fn has_return(statement: P<Node>) -> bool {
    let mut pending = vec![statement];
    while let Some(node) = pending.pop() {
        if has_a_this_of_its_own(node) || node.kind() == Kind::ArrowFunction {
            continue;
        }
        if node.kind() == Kind::ReturnStatement {
            return true;
        }
        node.for_each_child(&mut |child| {
            pending.push(child);
            false
        });
    }
    false
}

//! What a class field holds (TC5 step 4c, D75, `09-tc5` §9 "Step 4c"): `Sem::field_functions`.
//!
//! A field with a function as its initializer (`write = () => {}`) can be written in a constructor (`this.write = real`). The functions it holds once the
//! constructors of the class chain have run are `last`, those it can hold at any point of a construction are `all`. The value stays open (D60): other code may
//! write the field, and it is not searched for.

use std::sync::Arc;

use super::collect::unwrap_expression;
use super::flow::wrapped;
use super::view::{
    Binary, Conditional, NameToken, expression_of, initializer_of, members_of, statements_of,
};
use super::*;
use crate::flow::{DefId, FieldFunctions, MemberOf};

impl Sem {
    /// The functions the field `name` of instances of `class` holds: `None` when `name` is not a non-static class property whose initializer is a def
    /// (`Sem::member_of_class` says `Field`). Over the constructors from the class that declares the field down to `class` (`bases` reversed), each write
    /// `this.<name> = e`, in order, starting from `{initializer}`. `e` gives functions when it is a name the checker resolves to project functions, a function
    /// that is a def, or a `c ? a : b` of these; anything else gives none. A **certain** write makes `last` the functions of `e`; any other write adds them.
    /// `all` is the initializer and every write's functions. Kept per program per `(class, name)`.
    ///
    /// A write is certain when it is a plain `=` that is an expression statement directly in the constructor's block, no `return` is before it (outside nested
    /// functions), and nothing can have used the field before it: no `this` in an earlier statement other than as the object of an assignment's target, none in
    /// its own right side, none but such targets anywhere in the constructors above it in the chain, and none in a property initializer of the classes above it
    /// or its own class outside a function. A write in an arrow inside the constructor is not certain; in a `function`, a method or a class it is not a write
    /// of this field.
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
        let MemberOf::Field(init) = self.member_of_class(class, name, style) else {
            return None;
        };
        let bases = self.bases(class, style);
        let declaring = self.declaring_class(init, style)?;
        let at = bases.iter().position(|base| *base == declaring)?;
        let chain: Vec<DefId> = bases[..=at].iter().rev().copied().collect();

        let _scope = self.region.enter();
        let mut checker = self.checker();
        let mut last = vec![init];
        let mut all = vec![init];
        // whether anything that runs before the constructor being read can have used the field
        let mut used_before = false;
        for &class in &chain {
            let class = self.func(class)?;
            let class_node = self.node_of(class, style)?;
            // the property initializers of the class run before its constructor's body, outside a function
            used_before |= members_of(class_node).iter().any(|&member| {
                member.kind() == Kind::PropertyDeclaration
                    && !ast::is_static(member)
                    && initializer_of(member).is_some_and(|node| uses_this(node, true))
            });
            let Some(body) = self
                .constructor_of(class, style)
                .and_then(|constructor| self.node_of(constructor, style))
                .and_then(|node| node.body())
            else {
                continue;
            };
            let mut used_in_body = used_before;
            let mut returned = false;
            for &statement in statements_of(body) {
                for write in writes_in(statement, name) {
                    let certain = write.certain
                        && !used_in_body
                        && !returned
                        && !uses_this(write.value, false);
                    let given = self.functions_of(&mut checker, write.value, style);
                    if certain {
                        last = given.clone().unwrap_or_default();
                    } else if let Some(given) = &given {
                        last.extend(given);
                    }
                    all.extend(given.unwrap_or_default());
                }
                returned |= has_return(statement);
                used_in_body |= uses_this(statement, false);
            }
            used_before |= used_in_body;
        }
        let sorted = |mut ids: Vec<DefId>| -> Box<[DefId]> {
            ids.sort();
            ids.dedup();
            ids.into()
        };
        Some(FieldFunctions {
            last: sorted(last),
            all: sorted(all),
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

    /// The project functions the expression `node` gives, `None` when it is not one the layer can follow (`field_functions`).
    fn functions_of(
        &self,
        checker: &mut Checker,
        node: P<Node>,
        style: MarkerStyle<'_>,
    ) -> Option<Vec<DefId>> {
        let node = unwrap_expression(node);
        match node.kind() {
            Kind::ArrowFunction | Kind::FunctionExpression => {
                let file = File {
                    node: ast::get_source_file_of_node(node)?,
                    _sem: PhantomData,
                    _one_thread: PhantomData,
                };
                let defs = self.file_defs(file, style)?;
                let &index = defs.def_of.get(&node)?;
                Some(vec![self.def_id(Func::def(file, index))])
            }
            Kind::Identifier | Kind::PropertyAccessExpression => {
                let (functions, classes) = self.functions_named(checker, node, style);
                if functions.is_empty() || classes > 0 {
                    return None;
                }
                Some(
                    functions
                        .into_iter()
                        .map(|function| self.def_id(function))
                        .collect(),
                )
            }
            Kind::ConditionalExpression => {
                let conditional = Conditional::expect(node)?;
                let mut both = self.functions_of(checker, conditional.when_true(), style)?;
                both.extend(self.functions_of(checker, conditional.when_false(), style)?);
                Some(both)
            }
            _ => None,
        }
    }
}

/// One write `this.<name> = value` found in a statement.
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
            && binary.operator() == Kind::EqualsToken
            && is_this_property(binary.left(), name)
        {
            // the statement's one child expression is the assignment: its parent is the statement
            let direct = statement.kind() == Kind::ExpressionStatement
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

/// `this.<name>`, with an identifier as the name.
fn is_this_property(node: P<Node>, name: &str) -> bool {
    let node = unwrap_expression(node);
    node.kind() == Kind::PropertyAccessExpression
        && expression_of(node).is_some_and(|object| object.kind() == Kind::ThisKeyword)
        && node
            .name()
            .and_then(NameToken::cast)
            .is_some_and(|token| token.value() == name)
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

/// Whether `node` holds a `this` other than as the object of an assignment's target (`this.a = …`). Functions with a `this` of their own are entered too (they may
/// be handed the constructor's `this` by a name), unless `outside_functions`: a property initializer's function does not run at construction, so only what is
/// outside every function counts, an arrow included.
fn uses_this(node: P<Node>, outside_functions: bool) -> bool {
    let mut pending = vec![node];
    while let Some(node) = pending.pop() {
        if outside_functions && (has_a_this_of_its_own(node) || node.kind() == Kind::ArrowFunction)
        {
            continue;
        }
        if node.kind() == Kind::ThisKeyword && !is_target_object(node) {
            return true;
        }
        node.for_each_child(&mut |child| {
            pending.push(child);
            false
        });
    }
    false
}

/// `this` in `this.a = …`: the object of the access that is the left side of a plain assignment.
fn is_target_object(this: P<Node>) -> bool {
    let Some(access) = this.parent() else {
        return false;
    };
    access.kind() == Kind::PropertyAccessExpression
        && expression_of(access) == Some(this)
        && access.parent().is_some_and(|parent| {
            Binary::cast(parent).is_some_and(|binary| {
                binary.operator() == Kind::EqualsToken && binary.left() == access
            })
        })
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

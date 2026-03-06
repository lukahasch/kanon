use std::{
    collections::BTreeMap,
    fmt::{self, Display, Formatter, FormattingOptions},
    hash::Hash,
};

use derive_more::Display;
use either::Either;
use iter_tools::Itertools;
use ordered_float::OrderedFloat;

use crate::{error::Span, parser::lib::Spanned};

pub mod stores;
pub use stores::*;
pub mod graph;
pub use graph::*;

/// A unique identifier for a class of nodes in the store.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Display, Hash)]
pub struct Class(u128);

impl Class {
    /// Generates a new random Class identifier.
    pub fn random() -> Self {
        Self(uuid::Uuid::new_v4().as_u128())
    }
}

/// A trait representing a store that can hold nodes of type `N` along with their analysis information of type `A`.
pub trait Store<N, D, A>
where
    Self: Sized,
    N: Node,
    A: Analysis<N, D>,
    D: PartialEq + Children,
{
    /// Inserts the given node into the store, generating a new Class for it.
    fn insert(&mut self, node: N, data: D) -> Class;
    /// Inserts the given node along with its analysis information into the store,
    /// generating a new Class for it.
    fn insert_with_analysis(&mut self, node: N, data: D, analysis: A) -> Class;
    /// Merges the given analysis information into the existing analysis for the specified class.
    /// If the merge is successful, returns `Ok(())`. If the Class does not exist in the store, returns `Err(analysis)`.
    fn merge_analysis(&mut self, class: Class, analysis: A) -> Result<(), A>;
    /// Returns an iterattor over all classes in the store.
    fn classes(&self) -> impl Iterator<Item = Class> + '_;
    /// Returns an iterator over the nodes associated with the specified class.
    /// If the class does not exist in the store, returns `None`.
    fn iterate<'a>(&'a self, class: Class) -> Option<impl Iterator<Item = (&'a N, &'a D)> + 'a>
    where
        N: 'a,
        D: 'a,
        Self: 'a;
    /// Removes a class and its associated nodes from the store.
    /// Returns  `Some(nodes)` if the class existed, or `None` if it did not.
    fn remove(
        &mut self,
        class: Class,
    ) -> Option<(A, impl Iterator<Item = (N, D)> + use<N, D, A, Self>)>;
    /// Extracts the most optimal node from the specified class based on the provided cost function.
    /// If the class does not exist in the store or has no nodes, returns `None`.
    fn extract<'a>(&'a self, class: Class, cost: &'a impl Cost<N, D, A>) -> Option<(&'a N, &'a D)> {
        let nodes = self.iterate(class)?;
        nodes.min_by_key(|(node, data)| cost.cost(node, data, self))
    }
    /// Extracts the most optimal node from the specified class along with its cost value
    /// based on the provided cost function.
    /// If the class does not exist in the store or has no nodes, returns `None`.
    fn extract_with_value<'a>(
        &'a self,
        class: Class,
        cost: &'a impl Cost<N, D, A>,
    ) -> Option<((&'a N, &'a D), OrderedFloat<f64>)> {
        let nodes = self.iterate(class)?;
        nodes
            .map(|(node, data)| {
                let c = cost.cost(node, data, self);
                ((node, data), c)
            })
            .min_by_key(|(_, c)| *c)
    }
    /// Returns the Analysis information associated with the specified class.
    /// If the class does not exist in the store, returns `None`.
    fn analysis(&self, class: Class) -> Option<&A>;
    /// Returns a mutable reference to the Analysis information associated with the specified class.
    /// If the class does not exist in the store, returns `None`.
    fn analysis_mut(&mut self, class: Class) -> Option<&mut A>;
    /// Searches the store using the provided searcher, returning an iterator over the search results.
    /// The searcher defines how to search each node in the store.
    fn search<'a, S>(&'a self, searcher: &'a S) -> impl Iterator<Item = S::Output> + 'a
    where
        S: Searcher<N, D, A>,
        N: 'a,
        D: 'a,
    {
        self.classes().flat_map(move |class| {
            let nodes = self
                .iterate(class)
                .expect("Incorrect implementation of Store::classes");
            nodes.filter_map(move |(node, data)| searcher.search(node, data, self))
        })
    }
    /// Mutates the nodes in the store using the provided searcher and mutator function.
    /// The searcher defines which nodes to mutate, and the mutator function defines how to mutate them.
    /// The mutator function takes the search result and a mutable reference to the node to be mutated.
    /// If the searcher finds no matching nodes, no mutation occurs.
    fn mutate<S>(
        &mut self,
        searcher: &S,
        mutator: impl for<'a> FnMut(S::Output, &'a mut N, &'a mut D),
    ) where
        S: Searcher<N, D, A>;
    /// Removes the specified class from the store and adds it to Self,
    /// returning `Some(class)` identifier in self if the class existed,
    /// and `None` if it did not.
    fn take(&mut self, class: Class, store: &mut impl Store<N, D, A>) -> Option<Class>;
}

pub trait Graph<N, D, A>
where
    Self: Sized + Store<N, D, A>,
    N: Node,
    A: Analysis<N, D>,
    D: PartialEq + Children,
    Class: GraphEq<Self>,
    N: GraphEq<Self>,
{
    #[allow(clippy::result_unit_err)]
    fn merge(&mut self, a: Class, b: Class) -> Result<(), ()>;
    fn equal<T: GraphEq<Self>>(&self, a: &T, b: &T) -> bool;
}

pub trait GraphEq<S> {
    fn equal(&self, other: &Self, store: &S) -> bool;
}

pub trait StackedStore<N, D, A>: Store<N, D, A>
where
    Self: Sized,
    N: Node,
    A: Analysis<N, D>,
    D: PartialEq + Children,
{
    type Child<'parent>: StackedStore<N, D, A> + 'parent
    where
        Self: 'parent;
    fn child<'parent>(&'parent self) -> Self::Child<'parent>;
    type Reduce;
    fn reduce<'parent>(child: Self::Child<'parent>) -> Self::Reduce;
    fn merge(&mut self, reduced: Self::Reduce);
}

pub trait Analysis<N, D>
where
    Self: Sized + Children,
    N: Node,
    D: PartialEq + Children,
{
    /// Analyzes the given node and produces an analysis result.
    fn analyze(node: &N, data: &D, store: &impl Store<N, D, Self>) -> Self;
    /// Merges another analysis result into this one.
    fn merge(&mut self, other: Self);
}

pub trait Children {
    fn children(&self) -> impl Iterator<Item = Class>;
    fn children_mut(&mut self) -> impl Iterator<Item = &mut Class>;
}

impl<T, V> Children for Either<T, V>
where
    T: Children,
{
    fn children(&self) -> impl Iterator<Item = Class> {
        gen {
            match self {
                Either::Left(n) => {
                    for i in n.children() {
                        yield i;
                    }
                }
                Either::Right(_) => {}
            }
        }
    }

    fn children_mut(&mut self) -> impl Iterator<Item = &mut Class> {
        gen {
            match self {
                Either::Left(n) => {
                    for i in n.children_mut() {
                        yield i;
                    }
                }
                Either::Right(_) => {}
            }
        }
    }
}

pub trait Node: Sized + Children + Hash + Eq {}

impl<T, V> Node for Either<T, V>
where
    T: Node,
    V: Eq + Hash,
{
}

pub trait Searcher<N, D, A>
where
    Self: Sized,
    N: Node,
    A: Analysis<N, D>,
    D: PartialEq + Children,
{
    type Output;
    /// Searches the given node within the context of the provided store,
    /// returning `None` if no result is found, or `Some(Output)` if a result is found.
    fn search(&self, node: &N, data: &D, store: &impl Store<N, D, A>) -> Option<Self::Output>;
}

pub trait Show<N, D, A>
where
    N: Node,
    A: Analysis<N, D>,
    D: PartialEq + Children,
{
    fn show(node: &N, data: &D, store: &impl Store<N, D, A>, fmt: &mut Formatter) -> fmt::Result;
}

pub trait SExpr {
    const DATA: bool;
    /// Produces the first expression in S-expression format for this node type.
    /// Does not consider the child nodes, only the current node.
    fn head(&self) -> String;
}

impl<T, V> SExpr for Either<T, V>
where
    T: SExpr,
    V: Display,
{
    const DATA: bool = T::DATA;

    fn head(&self) -> String {
        match self {
            Either::Left(n) => n.head(),
            Either::Right(v) => format!("${}", v),
        }
    }
}

pub struct Complexity;

impl<N, D, A> Cost<N, D, A> for Complexity
where
    N: Node,
    A: Analysis<N, D>,
    D: PartialEq + Children,
{
    fn cost(&self, node: &N, _: &D, store: &impl Store<N, D, A>) -> OrderedFloat<f64> {
        node.children()
            .filter_map(|child_class| store.extract_with_value(child_class, &Complexity))
            .map(|(_, cost)| cost)
            .sum::<OrderedFloat<f64>>()
            + OrderedFloat(1.0)
    }
}

impl<N, D, A> Show<N, D, A> for N
where
    N: Node,
    A: Analysis<N, D>,
    N: SExpr,
    D: PartialEq + Display + Children,
{
    fn show(node: &N, data: &D, store: &impl Store<N, D, A>, fmt: &mut Formatter) -> fmt::Result {
        let children = node
            .children()
            .map(|class| {
                store
                    .extract(class, &Complexity)
                    .unwrap_or_else(|| panic!("Class {class} does not exist in store"))
            })
            .map(|(node, data)| {
                let mut buf = String::new();
                N::show(
                    node,
                    data,
                    store,
                    &mut Formatter::new(&mut buf, FormattingOptions::default()),
                )
                .unwrap();
                buf
            })
            .collect_vec();
        match (N::DATA, children.is_empty()) {
            (true, true) => write!(fmt, "{}{{{}}}", node.head(), data),
            (true, false) => write!(fmt, "({} {}){{{}}}", node.head(), children.join(" "), data),
            (false, true) => write!(fmt, "{}", node.head()),
            (false, false) => write!(fmt, "({} {})", node.head(), children.join(" ")),
        }
    }
}

pub trait Cost<N, D, A>
where
    Self: Sized,
    N: Node,
    A: Analysis<N, D>,
    D: PartialEq + Children,
{
    /// Computes the cost of the given node within the context of the provided store.
    fn cost(&self, node: &N, data: &D, store: &impl Store<N, D, A>) -> OrderedFloat<f64>;
}

impl<N, D> Analysis<N, D> for ()
where
    N: Node,
    D: PartialEq + Children,
{
    fn analyze(_node: &N, _data: &D, _store: &impl Store<N, D, ()>) -> Self {}
    fn merge(&mut self, _other: Self) {}
}

impl Children for () {
    fn children(&self) -> impl Iterator<Item = Class> {
        std::iter::empty()
    }
    fn children_mut(&mut self) -> impl Iterator<Item = &mut Class> {
        std::iter::empty()
    }
}

pub trait Insert<T> {
    fn insert(&mut self, value: Spanned<T>) -> Class;
}

impl Node for String {}
impl Children for String {
    fn children(&self) -> impl Iterator<Item = Class> {
        std::iter::empty()
    }
    fn children_mut(&mut self) -> impl Iterator<Item = &mut Class> {
        std::iter::empty()
    }
}

impl Children for Span {
    fn children(&self) -> impl Iterator<Item = Class> {
        std::iter::empty()
    }

    fn children_mut(&mut self) -> impl Iterator<Item = &mut Class> {
        std::iter::empty()
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Equal<T>(pub T);

impl<T, N, D, A> Searcher<N, D, A> for Equal<T>
where
    N: Node,
    T: PartialEq<N>,
    D: Children + PartialEq,
    A: Analysis<N, D>,
{
    type Output = ();
    fn search(&self, node: &N, _: &D, _: &impl Store<N, D, A>) -> Option<Self::Output> {
        if &self.0 == node { Some(()) } else { None }
    }
}

pub fn collect_children<N, D, A>(class: Class, store: &impl Store<N, D, A>, vec: &mut Vec<Class>)
where
    N: Node,
    D: Children + PartialEq,
    A: Analysis<N, D>,
{
    let nodes = store.iterate(class).expect("Invalid class in store");
    let analysis = store.analysis(class).expect("Invalid class in store");
    for child in analysis.children() {
        vec.push(child);
        collect_children(child, store, vec);
    }
    for (node, data) in nodes {
        for child in node.children() {
            vec.push(child);
            collect_children(child, store, vec);
        }
        for child in data.children() {
            vec.push(child);
            collect_children(child, store, vec);
        }
    }
}

pub fn collect_children_extract<N, D, A>(
    class: Class,
    store: &impl Store<N, D, A>,
    cost: &impl Cost<N, D, A>,
    vec: &mut Vec<Class>,
) where
    N: Node,
    D: Children + PartialEq,
    A: Analysis<N, D>,
{
    let analysis = store.analysis(class).expect("Invalid class in store");
    for child in analysis.children() {
        vec.push(child);
        collect_children_extract(child, store, cost, vec);
    }
    let (node, data) = store.extract(class, cost).expect("Invalid class in store");
    for child in node.children() {
        vec.push(child);
        collect_children_extract(child, store, cost, vec);
    }
    for child in data.children() {
        vec.push(child);
        collect_children_extract(child, store, cost, vec);
    }
}

use super::*;

/// A recursive expression store that holds nodes of type `N` along with their analysis information of type `A`.
/// This only stores a single representation of an Expression, i.e., it does not support multiple equivalent nodes per class.
pub struct RecExpr<N, D, A>
where
    N: Node,
    A: Analysis<N, D>,
    D: PartialEq + Children,
{
    main: Class,
    nodes: BTreeMap<Class, (N, D, A)>,
}

impl<N, D, A> RecExpr<N, D, A>
where
    N: Node,
    A: Analysis<N, D>,
    D: PartialEq + Children,
{
    pub fn build(f: impl FnOnce(&mut Self) -> (N, D)) -> Self {
        let mut expr = Self {
            main: Class::random(),
            nodes: BTreeMap::new(),
        };
        let (node, data) = f(&mut expr);
        let analysis = A::analyze(&node, &data, &expr);
        expr.nodes.insert(expr.main, (node, data, analysis));
        expr
    }

    pub fn try_build<E>(f: impl FnOnce(&mut Self) -> Result<(N, D), E>) -> Result<Self, E> {
        let mut expr = Self {
            main: Class::random(),
            nodes: BTreeMap::new(),
        };
        let (node, data) = f(&mut expr)?;
        let analysis = A::analyze(&node, &data, &expr);
        expr.nodes.insert(expr.main, (node, data, analysis));
        Ok(expr)
    }

    /// Displays the main node of the recursive expression using the provided formatter.
    /// If the main class is invalid, this function will panic.
    pub fn show(&self, fmt: &mut Formatter) -> fmt::Result
    where
        N: Show<N, D, A>,
    {
        if let Some((node, data, _)) = self.nodes.get(&self.main) {
            N::show(node, data, self, fmt)
        } else {
            panic!("RecExpr::show was called with an invalid main class")
        }
    }
}

impl<N, D, A> Display for RecExpr<N, D, A>
where
    N: Node,
    A: Analysis<N, D>,
    N: Show<N, D, A>,
    D: PartialEq + Children,
{
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        self.show(f)
    }
}

impl<N, D, A> Store<N, D, A> for RecExpr<N, D, A>
where
    N: Node,
    A: Analysis<N, D>,
    D: PartialEq + Children,
{
    fn insert(&mut self, node: N, data: D) -> Class {
        let class = Class::random();
        let analysis = A::analyze(&node, &data, self);
        self.nodes.insert(class, (node, data, analysis));
        class
    }
    fn insert_with_analysis(&mut self, node: N, data: D, analysis: A) -> Class {
        let class = Class::random();
        self.nodes.insert(class, (node, data, analysis));
        class
    }
    fn merge_analysis(&mut self, class: Class, analysis: A) -> Result<(), A> {
        if let Some((_, _, existing_analysis)) = self.nodes.get_mut(&class) {
            existing_analysis.merge(analysis);
            Ok(())
        } else {
            Err(analysis)
        }
    }
    fn classes(&self) -> impl Iterator<Item = Class> + '_ {
        self.nodes.keys().copied()
    }
    fn iterate<'a>(&'a self, class: Class) -> Option<impl Iterator<Item = (&'a N, &'a D)> + 'a>
    where
        N: 'a,
    {
        self.nodes
            .get(&class)
            .map(|(node, data, _)| std::iter::once((node, data)))
    }
    fn remove(&mut self, class: Class) -> Option<(A, impl Iterator<Item = (N, D)> + use<N, D, A>)> {
        self.nodes
            .remove(&class)
            .map(|(node, data, analysis)| (analysis, std::iter::once((node, data))))
    }

    fn analysis(&self, class: Class) -> Option<&A> {
        self.nodes.get(&class).map(|(_, _, analysis)| analysis)
    }
    fn analysis_mut(&mut self, class: Class) -> Option<&mut A> {
        self.nodes.get_mut(&class).map(|(_, _, analysis)| analysis)
    }

    fn mutate<S>(
        &mut self,
        searcher: &S,
        mut mutator: impl for<'a> FnMut(S::Output, &'a mut N, &'a mut D),
    ) where
        S: Searcher<N, D, A>,
    {
        let classes: Vec<Class> = self.classes().collect();
        for class in classes {
            let (node, data, _) = self.nodes.get(&class).expect("A class disappeared");
            if let Some(search_result) = searcher.search(node, data, self) {
                let node = self.nodes.get_mut(&class).expect("A class disappeared");
                mutator(search_result, &mut node.0, &mut node.1);
            }
        }
    }
    /// If the class contains multiple nodes the one with the least complexity will be taken.
    fn take(&mut self, class: Class, store: &mut impl Store<N, D, A>) -> Option<Class> {
        todo!()
    }
}

pub type RecPattern<N, D, A, V> = RecExpr<Either<N, V>, D, A>;

#[allow(clippy::type_complexity)]
pub struct StackedRecExpr<'a, N, D, A>
where
    N: Node,
    A: Analysis<N, D>,
    D: PartialEq + Children,
{
    parent: Option<Either<&'a StackedRecExpr<'a, N, D, A>, &'a RecExpr<N, D, A>>>,
    nodes: BTreeMap<Class, (N, D, A)>,
}

impl<'a, N, D, A> Store<N, D, A> for StackedRecExpr<'a, N, D, A>
where
    N: Node,
    A: Analysis<N, D>,
    D: PartialEq + Children,
{
    fn insert(&mut self, node: N, data: D) -> Class {
        let class = Class::random();
        let analysis = A::analyze(&node, &data, self);
        self.nodes.insert(class, (node, data, analysis));
        class
    }
    fn insert_with_analysis(&mut self, node: N, data: D, analysis: A) -> Class {
        let class = Class::random();
        self.nodes.insert(class, (node, data, analysis));
        class
    }
    fn merge_analysis(&mut self, class: Class, analysis: A) -> Result<(), A> {
        if let Some((_, _, existing_analysis)) = self.nodes.get_mut(&class) {
            existing_analysis.merge(analysis);
            Ok(())
        } else {
            Err(analysis)
        }
    }
    fn classes(&self) -> impl Iterator<Item = Class> {
        gen {
            for class in self.nodes.keys() {
                yield *class;
            }
            if let Some(parent) = &self.parent {
                match parent {
                    Either::Left(stack) => {
                        for class in Box::new(stack.classes()) {
                            yield class;
                        }
                    }
                    Either::Right(rec) => {
                        for class in rec.classes() {
                            yield class;
                        }
                    }
                }
            }
        }
    }
    fn iterate<'c>(&'c self, class: Class) -> Option<impl Iterator<Item = (&'c N, &'c D)> + 'c>
    where
        N: 'c,
        Self: 'c,
    {
        if let Some((node, data, _)) = self.nodes.get(&class) {
            return Some(std::iter::once((node, data)));
        };
        match &self.parent {
            Some(Either::Left(stack)) => Some(std::iter::once(stack.iterate(class)?.next()?)),
            Some(Either::Right(rec)) => Some(std::iter::once(rec.iterate(class)?.next()?)),
            None => None,
        }
    }
    #[allow(refining_impl_trait)]
    fn remove(&mut self, class: Class) -> Option<(A, impl Iterator<Item = (N, D)> + use<N, D, A>)> {
        self.nodes
            .remove(&class)
            .map(|(node, data, analysis)| (analysis, std::iter::once((node, data))))
    }
    fn extract<'c>(&'c self, class: Class, cost: &'c impl Cost<N, D, A>) -> Option<(&'c N, &'c D)> {
        let nodes = self.iterate(class)?;
        nodes.min_by_key(|(node, data)| cost.cost(node, data, self))
    }
    fn extract_with_value<'c>(
        &'c self,
        class: Class,
        cost: &'c impl Cost<N, D, A>,
    ) -> Option<((&'c N, &'c D), OrderedFloat<f64>)> {
        let nodes = self.iterate(class)?;
        nodes
            .map(|(node, data)| {
                let c = cost.cost(node, data, self);
                ((node, data), c)
            })
            .min_by_key(|(_, c)| *c)
    }

    fn analysis(&self, class: Class) -> Option<&A> {
        match self.nodes.get(&class) {
            Some((_, _, analysis)) => Some(analysis),
            None => match &self.parent {
                Some(Either::Left(stack)) => stack.analysis(class),
                Some(Either::Right(rec)) => rec.analysis(class),
                None => None,
            },
        }
    }
    fn analysis_mut(&mut self, class: Class) -> Option<&mut A> {
        match self.nodes.get_mut(&class) {
            Some((_, _, analysis)) => Some(analysis),
            None => None,
        }
    }
    fn search<'c, S>(&'c self, searcher: &'c S) -> impl Iterator<Item = S::Output> + 'c
    where
        S: Searcher<N, D, A>,
        N: 'c,
    {
        self.classes().flat_map(move |class| {
            let nodes = self
                .iterate(class)
                .expect("Incorrect implementation of Store::classes");
            nodes.filter_map(move |(node, data)| searcher.search(node, data, self))
        })
    }
    fn mutate<S>(
        &mut self,
        searcher: &S,
        mut mutator: impl for<'d> FnMut(S::Output, &'d mut N, &'d mut D),
    ) where
        S: Searcher<N, D, A>,
    {
        let classes: Vec<Class> = self.nodes.keys().copied().collect();
        for class in classes {
            let (node, data, _) = self.nodes.get(&class).expect("A class disappeared");
            if let Some(search_result) = searcher.search(node, data, self) {
                let node = self.nodes.get_mut(&class).expect("A class disappeared");
                mutator(search_result, &mut node.0, &mut node.1);
            }
        }
    }
    fn take(&mut self, class: Class, store: &mut impl Store<N, D, A>) -> Option<Class> {
        todo!()
    }
}

impl<'a, N, D, A> StackedStore<N, D, A> for StackedRecExpr<'a, N, D, A>
where
    N: Node,
    A: Analysis<N, D>,
    D: PartialEq + Children,
{
    type Child<'parent>
        = StackedRecExpr<'parent, N, D, A>
    where
        Self: 'parent;

    fn child<'parent>(&'parent self) -> Self::Child<'parent> {
        StackedRecExpr {
            parent: Some(Either::Left(self)),
            nodes: BTreeMap::new(),
        }
    }

    type Reduce = BTreeMap<Class, (N, D, A)>;

    fn reduce<'parent>(child: StackedRecExpr<'parent, N, D, A>) -> Self::Reduce {
        child.nodes
    }

    fn merge(&mut self, reduced: Self::Reduce) {
        for (k, v) in reduced {
            self.nodes.insert(k, v);
        }
    }
}

impl<N, D, A> StackedStore<N, D, A> for RecExpr<N, D, A>
where
    N: Node,
    A: Analysis<N, D>,
    D: PartialEq + Children,
{
    type Child<'parent>
        = StackedRecExpr<'parent, N, D, A>
    where
        Self: 'parent;

    fn child<'parent>(&'parent self) -> Self::Child<'parent> {
        StackedRecExpr {
            parent: Some(Either::Right(self)),
            nodes: BTreeMap::new(),
        }
    }

    type Reduce = BTreeMap<Class, (N, D, A)>;
    fn reduce<'parent>(child: Self::Child<'parent>) -> Self::Reduce {
        child.nodes
    }
    fn merge(&mut self, reduced: Self::Reduce) {
        for (k, v) in reduced {
            self.nodes.insert(k, v);
        }
    }
}

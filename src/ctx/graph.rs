use std::{
    collections::HashMap,
    fmt::Debug,
    hash::{DefaultHasher, Hasher},
};

use crate::arena::{Arena, Index};

use super::*;

pub struct Registry<V, A> {
    values: Arena<V>,
    hasher: fn(&V) -> u64,
    hash2value: HashMap<u64, Vec<Index>>,
    v2a: HashMap<Index, A>,
}

impl<V, A> Registry<V, A>
where
    V: PartialEq,
{
    pub fn new(hasher: fn(&V) -> u64) -> Self {
        Self {
            hasher,
            hash2value: HashMap::new(),
            values: Arena::new(),
            v2a: HashMap::new(),
        }
    }

    pub fn find(&self, hash: u64, mut condition: impl FnMut(&V) -> bool) -> Option<Index> {
        if let Some(possibilities) = self.hash2value.get(&hash) {
            for idx in possibilities {
                if let Some(existing) = self.values.get(*idx)
                    && condition(existing)
                {
                    return Some(*idx);
                }
            }
        }
        None
    }

    pub fn hash_buckets(&self) -> impl Iterator<Item = impl Iterator<Item = (&V, Index)>> + '_ {
        self.hash2value.values().map(move |indices| {
            indices.iter().map(move |idx| {
                let value = self.values.get(*idx).expect("Index missing");
                (value, *idx)
            })
        })
    }

    pub fn with_hash(&self, v: &V) -> Option<impl Iterator<Item = (&V, Index)>> {
        self.hash2value.get(&(self.hasher)(v)).map(|indices| {
            indices
                .iter()
                .map(move |idx| (self.values.get(*idx).expect("Index missing"), *idx))
        })
    }

    pub fn insert(&mut self, v: V) -> Index {
        let hash = (self.hasher)(&v);
        if let Some(possibilities) = self.hash2value.get(&hash) {
            for idx in possibilities {
                if let Some(existing) = self.values.get(*idx)
                    && *existing == v
                {
                    return *idx;
                }
            }
        }
        let index = self.values.insert(v);
        self.hash2value.entry(hash).or_default().push(index);
        index
    }

    pub fn get(&self, idx: Index) -> Option<&V> {
        self.values.get(idx)
    }

    pub fn assoc(&mut self, idx: Index, assoc: A) -> Result<(), A> {
        if self.values.contains(idx) {
            self.v2a.insert(idx, assoc);
            Ok(())
        } else {
            Err(assoc)
        }
    }

    pub fn get_assoc(&self, idx: Index) -> Option<&A> {
        self.v2a.get(&idx)
    }

    pub fn get_assoc_mut(&mut self, idx: Index) -> Option<&mut A> {
        self.v2a.get_mut(&idx)
    }

    pub fn remove(&mut self, idx: Index) -> Option<V> {
        let value = self.values.get(idx)?;
        let hash = (self.hasher)(value);
        if let Some(indices) = self.hash2value.get_mut(&hash) {
            indices.retain(|&i| i != idx);
            if indices.is_empty() {
                self.hash2value.remove(&hash);
            }
        }
        self.v2a.remove(&idx);
        self.values.remove(idx)
    }

    pub fn mutate<O>(&mut self, idx: Index, f: impl FnOnce(&mut V) -> O) -> Option<O> {
        let value = self.values.get_mut(idx)?;
        let hash = (self.hasher)(value);
        let result = f(value);
        let new_hash = (self.hasher)(value);
        if hash != new_hash {
            if let Some(indices) = self.hash2value.get_mut(&hash) {
                indices.retain(|&i| i != idx);
                if indices.is_empty() {
                    self.hash2value.remove(&hash);
                }
            }
            self.hash2value.entry(new_hash).or_default().push(idx);
        }
        Some(result)
    }

    pub fn mutate_all(&mut self, mut f: impl FnMut(&mut V)) {
        let indices = self.values.indices().collect_vec();
        for index in indices {
            self.mutate(index, |v| f(v));
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Canonical<T>(pub T);

pub struct CanonicalMap<T>
where
    T: Copy + Hash + Eq,
{
    t2c: HashMap<T, Canonical<T>>,
    c2t: HashMap<Canonical<T>, Vec<T>>,
}

impl<T> Default for CanonicalMap<T>
where
    T: Copy + Hash + Eq,
{
    fn default() -> Self {
        Self::new()
    }
}

impl<T> CanonicalMap<T>
where
    T: Copy + Hash + Eq,
{
    pub fn new() -> Self {
        Self {
            t2c: HashMap::new(),
            c2t: HashMap::new(),
        }
    }

    pub fn get(&self, value: T) -> Option<Canonical<T>> {
        self.t2c.get(&value).copied()
    }

    pub fn insert(&mut self, value: T) -> Canonical<T> {
        self.t2c.insert(value, Canonical(value));
        self.c2t.entry(Canonical(value)).or_default().push(value);
        Canonical(value)
    }

    pub fn get_or_insert(&mut self, value: T) -> Canonical<T> {
        if let Some(canonical_value) = self.t2c.get(&value).copied() {
            canonical_value
        } else {
            self.insert(value)
        }
    }

    pub fn remove(&mut self, value: T) -> Option<Canonical<T>> {
        let value = self.get(value)?;
        if let Some(originals) = self.c2t.remove(&value) {
            for original in originals {
                self.t2c.remove(&original);
            }
            Some(Canonical(value.0))
        } else {
            Some(Canonical(value.0))
        }
    }

    pub fn remap(&mut self, from: Canonical<T>, to: Canonical<T>) -> Option<Vec<T>> {
        if let Some(originals) = self.c2t.remove(&from) {
            for original in &originals {
                self.t2c.insert(*original, to);
                self.c2t.entry(to).or_default().push(*original);
            }
            Some(originals)
        } else {
            None
        }
    }
}

pub struct EGraph<N, D, A>
where
    N: Node,
    A: Analysis<N, D>,
    D: PartialEq + Children,
{
    classes: HashMap<Canonical<Class>, ClassData<A>>,
    canonicals: CanonicalMap<Class>,
    nodes: Registry<(N, D), Canonical<Class>>,
}

pub struct ClassData<A> {
    analysis: A,
    nodes: Vec<Index>,
}

impl<N, D, A> EGraph<N, D, A>
where
    N: Node + Debug,
    A: Analysis<N, D>,
    D: PartialEq + Children,
{
    fn insert_into_class(&mut self, canonical: Canonical<Class>, idx: Index, merge: A) {
        match self.classes.get_mut(&canonical) {
            Some(ClassData { analysis, nodes }) => {
                analysis.merge(merge);
                nodes.push(idx);
                self.nodes.assoc(idx, canonical).expect("Node must exist");
            }
            None => {
                let class_data = ClassData {
                    analysis: merge,
                    nodes: vec![idx],
                };
                self.classes.insert(canonical, class_data);
                self.nodes.assoc(idx, canonical).expect("Node must exist");
            }
        }
    }

    fn rebuild(&mut self) {
        let Some((a, b)) = self.nodes.hash_buckets().find_map(|bucket| {
            bucket.permutations(2).find_map(|vec| {
                let [((n1, _), idx1), ((n2, _), idx2)] = vec.as_slice() else {
                    return None;
                };
                if n1 == n2 {
                    let class1 = self.nodes.get_assoc(*idx1).expect("class must exist");
                    let class2 = self.nodes.get_assoc(*idx2).expect("class must exist");
                    if class1 != class2 {
                        Some((class1, class2))
                    } else {
                        None
                    }
                } else {
                    None
                }
            })
        }) else {
            return;
        };
        self.merge(a.0, b.0).expect("Merge must succeed");
    }
}

impl<N, D, A> Graph<N, D, A> for EGraph<N, D, A>
where
    N: Node + Debug,
    A: Analysis<N, D>,
    D: PartialEq + Children,
{
    fn merge(&mut self, a: Class, b: Class) -> Result<(), ()> {
        // mutate all classes to their canonical counterpart
        let a = match self.canonicals.get(a) {
            Some(canonical) => canonical,
            None => return Err(()),
        };
        let b = match self.canonicals.get(b) {
            Some(canonical) => canonical,
            None => return Err(()),
        };
        let ClassData {
            mut analysis,
            nodes,
        } = self.classes.remove(&a).expect("Class must exist");
        for node in &nodes {
            self.nodes.assoc(*node, b).expect("Node must exist");
        }
        let ClassData {
            analysis: analysis_b,
            nodes: nodes_b,
        } = self.classes.get_mut(&b).expect("Class must exist");
        let options = self.canonicals.remap(a, b).expect("Remap must succeed");
        analysis_b.children_mut().for_each(|child_class| {
            if options.contains(child_class) {
                *child_class = b.0;
            }
        });
        analysis.children_mut().for_each(|child_class| {
            if options.contains(child_class) {
                *child_class = b.0;
            }
        });
        analysis_b.merge(analysis);
        nodes_b.extend(nodes);
        self.nodes.mutate_all(|(node, data)| {
            node.children_mut().for_each(|child_class| {
                if options.contains(child_class) {
                    *child_class = b.0;
                }
            });
            data.children_mut().for_each(|child_class| {
                if options.contains(child_class) {
                    *child_class = b.0;
                }
            })
        });
        let Some((a, b)) = self.nodes.hash_buckets().find_map(|bucket| {
            bucket.permutations(2).find_map(|vec| {
                let [((n1, _), idx1), ((n2, _), idx2)] = vec.as_slice() else {
                    return None;
                };
                if n1 == n2 {
                    let class1 = self.nodes.get_assoc(*idx1).expect("class must exist");
                    let class2 = self.nodes.get_assoc(*idx2).expect("class must exist");
                    if class1 != class2 {
                        Some((class1, class2))
                    } else {
                        None
                    }
                } else {
                    None
                }
            })
        }) else {
            return Ok(());
        };
        become self.merge(a.0, b.0);
    }

    fn equal<T: GraphEq<Self>>(&self, a: &T, b: &T) -> bool {
        a.equal(b, self)
    }
}

impl<N, D, A> GraphEq<EGraph<N, D, A>> for N
where
    N: Node + Debug,
    A: Analysis<N, D>,
    D: PartialEq + Children,
{
    fn equal(&self, other: &Self, store: &EGraph<N, D, A>) -> bool {
        let mut hasher = DefaultHasher::new();
        self.hash(&mut hasher);
        let a = hasher.finish();
        let Some(a) = store.nodes.find(a, |(node, _)| node == self) else {
            return false;
        };
        let mut hasher = DefaultHasher::new();
        other.hash(&mut hasher);
        let b = hasher.finish();
        let Some(b) = store.nodes.find(b, |(node, _)| node == self) else {
            return false;
        };
        store.nodes.get_assoc(a) == store.nodes.get_assoc(b)
    }
}

impl<N, D, A> GraphEq<EGraph<N, D, A>> for Class
where
    N: Node + Debug,
    A: Analysis<N, D>,
    D: PartialEq + Children,
{
    fn equal(&self, other: &Self, store: &EGraph<N, D, A>) -> bool {
        store.canonicals.get(*self) == store.canonicals.get(*other)
    }
}

impl<N, D, A> Store<N, D, A> for EGraph<N, D, A>
where
    N: Node + Debug,
    A: Analysis<N, D>,
    D: PartialEq + Children,
{
    fn insert(&mut self, node: N, data: D) -> Class {
        let index = self.nodes.insert((node, data));
        if let Some(class) = self.nodes.get_assoc(index) {
            return class.0;
        }
        let inserted = self.nodes.get(index).expect("Node missing");
        let (node, data) = inserted;
        let class = if let Some(mut classes) = self.nodes.with_hash(inserted)
            && let Some(idx) = classes.find_map(|((n, _), idx)| {
                if n == node && idx != index {
                    Some(idx)
                } else {
                    None
                }
            }) {
            *self
                .nodes
                .get_assoc(idx)
                .expect("Node did not have associated class")
        } else {
            self.canonicals.insert(Class::random())
        };
        let analysis = A::analyze(node, data, self);
        self.insert_into_class(class, index, analysis);
        class.0
    }

    fn insert_with_analysis(&mut self, node: N, data: D, analysis: A) -> Class {
        let index = self.nodes.insert((node, data));
        if let Some(class) = self.nodes.get_assoc(index) {
            return class.0;
        }
        let inserted = self.nodes.get(index).expect("Node missing");
        let (node, _) = inserted;
        let class = if let Some(mut classes) = self.nodes.with_hash(inserted)
            && let Some(idx) = classes.find_map(|((n, _), idx)| {
                if n == node && idx != index {
                    Some(idx)
                } else {
                    None
                }
            }) {
            *self
                .nodes
                .get_assoc(idx)
                .expect("Node did not have associated class")
        } else {
            self.canonicals.insert(Class::random())
        };
        self.insert_into_class(class, index, analysis);
        class.0
    }

    fn merge_analysis(&mut self, class: Class, other: A) -> Result<(), A> {
        if let Some(class_data) = self
            .canonicals
            .get(class)
            .and_then(|canonical| self.classes.get_mut(&canonical))
        {
            class_data.analysis.merge(other);
            Ok(())
        } else {
            Err(other)
        }
    }

    fn classes(&self) -> impl Iterator<Item = Class> + '_ {
        self.classes.keys().map(|Canonical(class)| *class)
    }

    fn iterate<'a>(&'a self, class: Class) -> Option<impl Iterator<Item = (&'a N, &'a D)> + 'a>
    where
        N: 'a,
        D: 'a,
        Self: 'a,
    {
        let canonical = self.canonicals.get(class)?;
        let ClassData { nodes, .. } = self.classes.get(&canonical)?;
        Some(
            nodes
                .iter()
                .map(|idx| self.nodes.get(*idx).expect("Node must exist"))
                .map(|(a, b)| (a, b)),
        )
    }
    fn remove(&mut self, class: Class) -> Option<(A, impl Iterator<Item = (N, D)> + use<N, D, A>)> {
        let canonical = self.canonicals.remove(class)?;
        let ClassData { analysis, nodes } = self.classes.remove(&canonical)?;
        let nodes = nodes
            .into_iter()
            .map(|idx| self.nodes.remove(idx).expect("Node must exist"))
            .collect_vec();
        Some((analysis, nodes.into_iter()))
    }
    fn analysis(&self, class: Class) -> Option<&A> {
        let canonical = self.canonicals.get(class)?;
        let ClassData { analysis, .. } = self.classes.get(&canonical)?;
        Some(analysis)
    }
    fn analysis_mut(&mut self, class: Class) -> Option<&mut A> {
        let canonical = self.canonicals.get(class)?;
        let ClassData { analysis, .. } = self.classes.get_mut(&canonical)?;
        Some(analysis)
    }
    fn mutate<S>(
        &mut self,
        searcher: &S,
        mut mutator: impl for<'a> FnMut(S::Output, &'a mut N, &'a mut D),
    ) where
        S: Searcher<N, D, A>,
    {
        let searched = self
            .classes
            .keys()
            .flat_map(|key| self.classes.get(key).expect("class missing").nodes.iter())
            .map(|idx| (idx, self.nodes.get(*idx).expect("Node must exist")))
            .filter_map(|(idx, (node, data))| Some((idx, searcher.search(node, data, self)?)))
            .collect_vec();
        for (idx, output) in searched {
            self.nodes
                .mutate(*idx, |(node, data)| mutator(output, node, data))
                .expect("Node missing");
        }
        self.rebuild();
    }
    fn take(&mut self, class: Class, store: &mut impl Store<N, D, A>) -> Option<Class> {
        todo!()
    }
}

impl<N, D, A> Default for EGraph<N, D, A>
where
    N: Node,
    A: Analysis<N, D>,
    D: PartialEq + Children,
{
    fn default() -> Self {
        Self::new()
    }
}

impl<N, D, A> EGraph<N, D, A>
where
    N: Node,
    A: Analysis<N, D>,
    D: PartialEq + Children,
{
    pub fn new() -> Self {
        Self {
            classes: HashMap::new(),
            canonicals: CanonicalMap::new(),
            nodes: Registry::new(|(n, _)| {
                let mut hasher = DefaultHasher::new();
                n.hash(&mut hasher);
                hasher.finish()
            }),
        }
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;

    #[test]
    fn test_egraph_insert() {
        let mut egraph: EGraph<String, String, ()> = EGraph::new();
        let class1 = egraph.insert("node1".to_string(), "data1".to_string());
        let class2 = egraph.insert("node2".to_string(), "data2".to_string());
        assert_ne!(class1, class2);

        let class_a = egraph.insert("nodeA".to_string(), "dataA".to_string());
        let class_b = egraph.insert("nodeA".to_string(), "dataA".to_string());
        assert_eq!(class_a, class_b);

        let class_c = egraph.insert("nodeA".to_string(), "dataB".to_string());
        assert_eq!(class_a, class_c);
    }

    #[test]
    fn test_egraph_iterate() {
        let mut egraph: EGraph<String, String, ()> = EGraph::new();
        let class1 = egraph.insert("node1".to_string(), "data1".to_string());
        let class2 = egraph.insert("node1".to_string(), "data2".to_string());
        assert_eq!(class1, class2);
        let mut iter = egraph.iterate(class1).expect("Class should exist");
        assert_eq!(
            iter.next(),
            Some((&"node1".to_string(), &"data1".to_string()))
        );
        assert_eq!(
            iter.next(),
            Some((&"node1".to_string(), &"data2".to_string()))
        );
        assert_eq!(iter.next(), None);
    }

    #[test]
    fn test_mutate_rebuild() {
        let mut egraph: EGraph<String, (), ()> = EGraph::new();
        let class1 = egraph.insert("node1".to_string(), ());
        let class2 = egraph.insert("node2".to_string(), ());
        assert_ne!(class1, class2);
        egraph.mutate(&Equal("node2"), |_, node, _| {
            *node = "node1".to_string();
        });
        assert!(egraph.equal(&class1, &class2));
        assert!(egraph.equal(&"node1".to_string(), &"node1".to_string()));
    }
}

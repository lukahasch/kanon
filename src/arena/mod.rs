#[derive(Debug, Clone, PartialEq, Eq, Copy, Hash, PartialOrd, Ord)]
pub struct Index {
    index: usize,
    generation: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Entry<T> {
    Occupied {
        generation: u32,
        value: T,
    },
    /// Next free is a delta to the current index
    Vacant {
        next_free: usize,
        generation: u32,
    },
    Empty {
        generation: u32,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Arena<T> {
    array: Vec<Entry<T>>,
    first_free: usize,
}

impl<T> Default for Arena<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T> Arena<T> {
    pub fn new() -> Self {
        Self {
            array: Vec::from([Entry::Vacant {
                next_free: 1,
                generation: 0,
            }]),
            first_free: 0,
        }
    }

    pub fn insert(&mut self, val: T) -> Index {
        if self.first_free >= self.array.len() {
            self.array.push(Entry::Vacant {
                next_free: self.array.len() + 1,
                generation: 0,
            });
            self.first_free = self.array.len() - 1;
        }
        let (next_free, generation) = match &self.array[self.first_free] {
            Entry::Vacant {
                next_free,
                generation,
            } => (*next_free, *generation),
            Entry::Occupied { .. } => unreachable!("First free points to an occupied entry"),
            Entry::Empty { .. } => unreachable!("First free points to an empty entry"),
        };
        self.array[self.first_free] = Entry::Occupied {
            generation: generation + 1,
            value: val,
        };
        let index = Index {
            index: self.first_free,
            generation: generation + 1,
        };
        self.first_free = next_free;
        index
    }

    pub fn get(&self, index: Index) -> Option<&T> {
        match &self.array[index.index] {
            Entry::Occupied { generation, value } if *generation == index.generation => Some(value),
            _ => None,
        }
    }

    pub fn get_mut(&mut self, index: Index) -> Option<&mut T> {
        match &mut self.array[index.index] {
            Entry::Occupied { generation, value } if *generation == index.generation => Some(value),
            _ => None,
        }
    }

    /// Remove the unnecessary reverse by using iterators instead
    pub fn get_many_mut(&mut self, mut indices: Vec<Index>) -> Option<Vec<&mut T>> {
        if !indices.is_sorted_by_key(|idx| idx.index) {
            indices.sort_by_key(|idx| idx.index);
        }
        for pair in indices.windows(2) {
            if pair[0].index == pair[1].index {
                return None;
            }
        }
        let mut output: Vec<&mut T> = Vec::with_capacity(indices.len());
        let mut state: &mut [Entry<T>] = &mut self.array;
        loop {
            let Some(idx) = indices.pop() else {
                output.reverse();
                return Some(output);
            };
            let (front, back) = state.split_at_mut(idx.index);
            match &mut back[0] {
                Entry::Occupied { generation, value } if *generation == idx.generation => {
                    output.push(value);
                }
                _ => return None,
            }
            state = front;
        }
    }

    pub fn remove(&mut self, index: Index) -> Option<T> {
        let generation = match &self.array[index.index] {
            Entry::Occupied { generation, .. } => *generation,
            _ => return None,
        };
        if generation != index.generation {
            return None;
        }
        let value =
            match std::mem::replace(&mut self.array[index.index], Entry::Empty { generation }) {
                Entry::Occupied { value, .. } => value,
                _ => unreachable!("Checked above that entry is occupied"),
            };
        self.update_free_list(index.index);
        Some(value)
    }

    fn update_free_list(&mut self, index: usize) {
        let generation = match &self.array[index] {
            Entry::Empty { generation } => *generation,
            _ => unreachable!("update_free_list called on non-empty entry"),
        };
        if index < self.first_free {
            self.array[index] = Entry::Vacant {
                next_free: self.first_free,
                generation,
            };
            self.first_free = index;
        } else {
            let mut last_free = self.first_free;
            let next_free = loop {
                while last_free >= self.array.len() {
                    self.array.push(Entry::Vacant {
                        next_free: self.array.len() + 1,
                        generation: 0,
                    });
                }
                let Entry::Vacant { next_free, .. } = &self.array[last_free] else {
                    unreachable!("Free list corrupted");
                };
                if *next_free > index {
                    break *next_free;
                } else {
                    last_free = *next_free;
                }
            };
            self.array[index] = Entry::Vacant {
                next_free,
                generation,
            };
            match &mut self.array[last_free] {
                Entry::Vacant { next_free, .. } => {
                    *next_free = index;
                }
                _ => unreachable!("Free list corrupted"),
            };
        }
    }

    pub fn contains(&self, index: Index) -> bool {
        match self.array.get(index.index) {
            Some(Entry::Occupied { generation, .. }) if *generation == index.generation => true,
            _ => false,
        }
    }

    pub fn indices(&self) -> impl Iterator<Item = Index> {
        gen {
            for (i, entry) in self.array.iter().enumerate() {
                if let Entry::Occupied { generation, .. } = entry {
                    yield Index {
                        index: i,
                        generation: *generation,
                    };
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_arena_insert() {
        let mut arena = Arena::new();
        let idx1 = arena.insert(10);
        let idx2 = arena.insert(20);
        assert_eq!(idx1.index, 0);
        assert_eq!(idx2.index, 1);
        assert_eq!(idx1.generation, 1);
        assert_eq!(idx2.generation, 1);
    }

    #[test]
    fn test_arena_remove() {
        let mut arena = Arena::new();
        let idx1 = arena.insert(10);
        let idx2 = arena.insert(20);
        let val1 = arena.remove(idx1).unwrap();
        assert_eq!(val1, 10);
        let val2 = arena.remove(idx2).unwrap();
        assert_eq!(val2, 20);
    }

    #[test]
    fn test_arena_remove_insert() {
        let mut arena = Arena::new();
        let idx1 = arena.insert(10); // index 0, gen 1
        let idx2 = arena.insert(20); // index 1, gen 1
        let val1 = arena.remove(idx1).unwrap();
        assert_eq!(val1, 10);
        let idx3 = arena.insert(30); // should reuse index 0
        assert_eq!(idx3.index, 0);
        assert_eq!(idx3.generation, 2); // generation should be incremented
        let val3 = arena.remove(idx3).unwrap();
        assert_eq!(val3, 30);
        let val2 = arena.remove(idx2).unwrap();
        assert_eq!(val2, 20);
    }

    #[test]
    fn get_many_mut_works() {
        let mut arena = Arena::new();
        let idx1 = arena.insert(10);
        let idx2 = arena.insert(20);
        let idx3 = arena.insert(30);

        let indices = vec![idx1, idx3];
        let mut values = arena.get_many_mut(indices).unwrap();

        dbg!(&values);

        assert_eq!(*values[0], 10);
        assert_eq!(*values[1], 30);

        *values[0] = 100;
        *values[1] = 300;

        assert_eq!(*arena.get(idx1).unwrap(), 100);
        assert_eq!(*arena.get(idx2).unwrap(), 20);
        assert_eq!(*arena.get(idx3).unwrap(), 300);
    }
}

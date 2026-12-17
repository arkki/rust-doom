//! Typed arenas with generation-checked handles (ADR 0001, decision 4).
//!
//! The original engine linked map objects and thinkers with raw pointers
//! into a zone allocator. Here they live in growable arenas and reference
//! each other through `Handle` values: a slot index plus a generation
//! counter. Removing a value frees the slot and bumps its generation, so a
//! stale handle never resolves — the whole class of dangling-pointer bugs
//! disappears, and savegames become serialising plain data.

use std::fmt;
use std::marker::PhantomData;

/// A typed reference into an `Arena<T>`: slot index plus generation.
///
/// Plain copyable data, so handles serialise with the game state.
//
// Copy/Clone are implemented manually below: a handle is two integers and
// is Copy for every T (the derive would require T: Copy).
#[derive(Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Handle<T> {
    index: u32,
    generation: u32,
    _type: PhantomData<fn() -> T>,
}

impl<T> Clone for Handle<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> Copy for Handle<T> {}

impl<T> Handle<T> {
    /// Slot index this handle points at.
    pub fn index(&self) -> u32 {
        self.index
    }

    /// Generation of the slot at the time the handle was issued.
    pub fn generation(&self) -> u32 {
        self.generation
    }

    /// Rebuilds a handle from its serialised parts.
    pub fn from_parts(index: u32, generation: u32) -> Handle<T> {
        Handle {
            index,
            generation,
            _type: PhantomData,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Slot<T> {
    /// Occupied by a value stored at this generation.
    Live { generation: u32, value: T },
    /// Freed; the next insert here uses `generation`.
    Free { generation: u32 },
}

impl<T> Slot<T> {
    fn generation(&self) -> u32 {
        match self {
            Slot::Live { generation, .. } | Slot::Free { generation } => *generation,
        }
    }
}

/// A growable slab of `T` with generation-checked handles.
pub struct Arena<T> {
    slots: Vec<Slot<T>>,
    free: Vec<u32>,
}

impl<T> Default for Arena<T> {
    fn default() -> Self {
        Arena::new()
    }
}

impl<T> Arena<T> {
    pub fn new() -> Arena<T> {
        Arena {
            slots: Vec::new(),
            free: Vec::new(),
        }
    }

    /// Number of live values.
    pub fn len(&self) -> usize {
        self.slots.len() - self.free.len()
    }

    /// True when no values are stored.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Stores a value and returns a handle to it.
    ///
    /// Free slots are handed out in ascending index order so that a saved
    /// arena restores to byte-identical behaviour.
    pub fn insert(&mut self, value: T) -> Handle<T> {
        if let Some(pos) = self
            .free
            .iter()
            .enumerate()
            .min_by_key(|(_, index)| **index)
            .map(|(pos, _)| pos)
        {
            let index = self.free.remove(pos);
            let generation = self.slots[index as usize].generation();
            self.slots[index as usize] = Slot::Live { generation, value };
            self.make_handle(index, generation)
        } else {
            let index = self.slots.len() as u32;
            self.slots.push(Slot::Live {
                generation: 0,
                value,
            });
            self.make_handle(index, 0)
        }
    }

    fn make_handle(&self, index: u32, generation: u32) -> Handle<T> {
        Handle {
            index,
            generation,
            _type: PhantomData,
        }
    }

    /// The value behind a live handle, or `None` for a stale handle.
    pub fn get(&self, handle: Handle<T>) -> Option<&T> {
        let slot = self.slots.get(handle.index as usize)?;
        match slot {
            Slot::Live { generation, value } if *generation == handle.generation => Some(value),
            _ => None,
        }
    }

    /// Mutable access behind a live handle, or `None` for a stale handle.
    pub fn get_mut(&mut self, handle: Handle<T>) -> Option<&mut T> {
        let slot = self.slots.get_mut(handle.index as usize)?;
        match slot {
            Slot::Live { generation, value } if *generation == handle.generation => Some(value),
            _ => None,
        }
    }

    /// Removes the value behind a live handle and frees its slot.
    pub fn remove(&mut self, handle: Handle<T>) -> Option<T> {
        let slot = self.slots.get_mut(handle.index as usize)?;
        match slot {
            Slot::Live { generation, .. } if *generation == handle.generation => {
                let generation = *generation;
                let taken = std::mem::replace(
                    slot,
                    Slot::Free {
                        generation: generation.wrapping_add(1),
                    },
                );
                match taken {
                    Slot::Live { value, .. } => {
                        self.free.push(handle.index);
                        Some(value)
                    }
                    Slot::Free { .. } => unreachable!("checked Live above"),
                }
            }
            _ => None,
        }
    }

    /// Iterates live values with their handles, in slot order.
    pub fn iter(&self) -> impl Iterator<Item = (Handle<T>, &T)> {
        self.slots
            .iter()
            .enumerate()
            .filter_map(|(index, slot)| match slot {
                Slot::Live { generation, value } => {
                    Some((self.make_handle(index as u32, *generation), value))
                }
                Slot::Free { .. } => None,
            })
    }

    /// Restores one slot from serialised state, in ascending slot order.
    ///
    /// `value` is `Some` for a live slot, `None` for a free one; the free
    /// list derives automatically (ascending), matching the insertion
    /// discipline.
    pub fn restore_slot(&mut self, index: usize, generation: u32, value: Option<T>) {
        while self.slots.len() <= index {
            self.slots.push(Slot::Free { generation: 0 });
        }
        match value {
            Some(value) => {
                self.slots[index] = Slot::Live { generation, value };
            }
            None => {
                self.slots[index] = Slot::Free { generation };
                self.free.push(index as u32);
                self.free.sort_unstable();
            }
        }
    }

    /// Number of slots, live or free.
    pub fn slots_len(&self) -> usize {
        self.slots.len()
    }

    /// The generation of a slot (live or free), for serialisation.
    pub fn slot_generation(&self, index: usize) -> u32 {
        self.slots[index].generation()
    }

    /// A live slot's value, for serialisation.
    pub fn slot_value(&self, index: usize) -> Option<&T> {
        match &self.slots[index] {
            Slot::Live { value, .. } => Some(value),
            Slot::Free { .. } => None,
        }
    }

    /// Whether a slot is live.
    pub fn slot_is_live(&self, index: usize) -> bool {
        matches!(self.slots[index], Slot::Live { .. })
    }
}

impl<T: fmt::Debug> fmt::Debug for Arena<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Arena")
            .field("len", &self.len())
            .field("slots", &self.slots.len())
            .finish()
    }
}

impl<T: Clone> Clone for Arena<T> {
    fn clone(&self) -> Self {
        Arena {
            slots: self.slots.clone(),
            free: self.free.clone(),
        }
    }
}

impl<T: PartialEq> PartialEq for Arena<T> {
    fn eq(&self, other: &Self) -> bool {
        self.slots == other.slots
    }
}

impl<T: Eq> Eq for Arena<T> {}

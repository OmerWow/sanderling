/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

use std::fmt;
use std::ops::Deref;
use std::sync::Arc;

use ipc_channel::ipc::IpcSharedMemory;
use malloc_size_of::MallocSizeOf;
use serde::de::{Error, VariantAccess, Visitor};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::generic_channel::use_ipc;

/// Sanderling: up to this many bytes travel in the message itself, also to another process. Shared
/// memory costs several calls of the system on both sides, and Windows takes much longer for them
/// than for a copy. Games upload hundreds of small buffers for a frame.
const MOST_BYTES_IN_MESSAGE: usize = 4096;

/// Whether this many bytes need memory that another process can open.
fn needs_ipc(length: usize) -> bool {
    length > MOST_BYTES_IN_MESSAGE && use_ipc()
}

#[derive(Clone)]
pub struct GenericSharedMemory(GenericSharedMemoryVariant);

#[derive(Clone)]
enum GenericSharedMemoryVariant {
    Ipc(IpcSharedMemory),
    InProcess(Arc<Vec<u8>>),
}

impl AsRef<[u8]> for GenericSharedMemory {
    fn as_ref(&self) -> &[u8] {
        self
    }
}

impl Deref for GenericSharedMemory {
    type Target = [u8];

    #[inline]
    fn deref(&self) -> &[u8] {
        match &self.0 {
            GenericSharedMemoryVariant::Ipc(ipc_shared_memory) => ipc_shared_memory,
            GenericSharedMemoryVariant::InProcess(items) => items.as_slice(),
        }
    }
}

impl MallocSizeOf for GenericSharedMemory {
    fn size_of(&self, ops: &mut malloc_size_of::MallocSizeOfOps) -> usize {
        match &self.0 {
            GenericSharedMemoryVariant::Ipc(_) => 0,
            GenericSharedMemoryVariant::InProcess(items) => items.size_of(ops),
        }
    }
}

impl GenericSharedMemory {
    pub fn from_bytes(bytes: &[u8]) -> Self {
        if needs_ipc(bytes.len()) {
            GenericSharedMemory(GenericSharedMemoryVariant::Ipc(
                IpcSharedMemory::from_bytes(bytes),
            ))
        } else {
            GenericSharedMemory(GenericSharedMemoryVariant::InProcess(Arc::new(
                bytes.to_owned(),
            )))
        }
    }

    /// Sanderling: the content of a file, without a copy, if it may be needed in other processes.
    ///
    /// # Safety
    ///
    /// Nobody may change the file. Never call `deref_mut` on the result.
    #[cfg(windows)]
    #[expect(unsafe_code)]
    pub unsafe fn from_file(file: &std::fs::File) -> Option<Self> {
        if !use_ipc() {
            return None;
        }
        // SAFETY: the caller promises it.
        let memory = unsafe { IpcSharedMemory::from_file(file) }.ok()?;
        Some(GenericSharedMemory(GenericSharedMemoryVariant::Ipc(memory)))
    }

    pub fn from_byte(data: u8, length: usize) -> Self {
        if needs_ipc(length) {
            GenericSharedMemory(GenericSharedMemoryVariant::Ipc(IpcSharedMemory::from_byte(
                data, length,
            )))
        } else {
            GenericSharedMemory(GenericSharedMemoryVariant::InProcess(Arc::new(vec![
                data;
                length
            ])))
        }
    }

    /// Build a `GenericSharedMemory` from a `Vec<u8>`.
    ///
    /// In single-process mode this allows reusing the Vec and the only cost is
    /// allocating a new Arc. Prefer over `Self::from_bytes` if ownership is
    /// transferred.
    pub fn from_vec(bytes: Vec<u8>) -> Self {
        if needs_ipc(bytes.len()) {
            GenericSharedMemory(GenericSharedMemoryVariant::Ipc(
                IpcSharedMemory::from_bytes(&bytes),
            ))
        } else {
            GenericSharedMemory(GenericSharedMemoryVariant::InProcess(Arc::new(bytes)))
        }
    }

    /// Build a `GenericSharedMemory` from an `Arc<Vec<u8>>`.
    ///
    /// In single-process mode this allows creating shared memory without copying.
    pub fn from_arc_vec(arc: Arc<Vec<u8>>) -> Self {
        if needs_ipc(arc.len()) {
            GenericSharedMemory(GenericSharedMemoryVariant::Ipc(
                IpcSharedMemory::from_bytes(&arc),
            ))
        } else {
            GenericSharedMemory(GenericSharedMemoryVariant::InProcess(arc))
        }
    }

    /// Free operation in single process mode.
    /// If multiple `GenericSharedmemory` point to the same value this is safe to use and only effects the value currently hold.
    /// Sanderling: see [`ipc_channel::ipc::keep_shared`].
    pub fn deserialize_shared<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        ipc_channel::ipc::keep_shared(|| Self::deserialize(deserializer))
    }

    /// Sanderling: whether another process can use the same memory.
    pub fn is_between_processes(&self) -> bool {
        matches!(self.0, GenericSharedMemoryVariant::Ipc(_))
    }

    /// Sanderling: how much of a message to another process this takes.
    pub fn bytes_in_message(&self) -> usize {
        match &self.0 {
            GenericSharedMemoryVariant::Ipc(_) => 0,
            GenericSharedMemoryVariant::InProcess(items) => items.len(),
        }
    }

    pub fn into_arc_vec(self) -> Arc<Vec<u8>> {
        match self.0 {
            GenericSharedMemoryVariant::Ipc(ipc_shared_memory) => {
                Arc::new(ipc_shared_memory.to_vec())
            },
            GenericSharedMemoryVariant::InProcess(arc) => arc,
        }
    }

    /// Sanderling: whether nobody else has this memory, in any process. None if that is not known.
    fn is_only_one(&self) -> Option<bool> {
        match &self.0 {
            GenericSharedMemoryVariant::Ipc(memory) => memory.is_only_one(),
            GenericSharedMemoryVariant::InProcess(arc) => Some(Arc::strong_count(arc) == 1),
        }
    }

    /// Sanderling: `length` bytes that `fill` writes. They are 0 before. Unlike [`Self::from_bytes`]
    /// this needs no copy.
    pub fn filled(length: usize, fill: impl FnOnce(&mut [u8])) -> Self {
        let mut shared_memory = if needs_ipc(length) {
            GenericSharedMemory(GenericSharedMemoryVariant::Ipc(IpcSharedMemory::from_byte(
                0, length,
            )))
        } else {
            GenericSharedMemory(GenericSharedMemoryVariant::InProcess(Arc::new(vec![
                0;
                length
            ])))
        };
        // SAFETY: nobody else has it yet.
        #[expect(unsafe_code)]
        fill(unsafe { shared_memory.deref_mut() });
        shared_memory
    }

    pub fn from_bytes_with_mutator(bytes: &[u8], mutator: impl FnOnce(&mut [u8])) -> Self {
        let mut shared_memory = Self::from_bytes(bytes);
        match &mut shared_memory.0 {
            GenericSharedMemoryVariant::Ipc(ipc_shared_memory) => {
                #[expect(unsafe_code)]
                unsafe {
                    mutator(ipc_shared_memory.deref_mut())
                }
            },
            GenericSharedMemoryVariant::InProcess(arc) => mutator(
                Arc::get_mut(arc)
                    .expect("Arc just created from bytes")
                    .as_mut_slice(),
            ),
        }
        shared_memory
    }

    #[expect(unsafe_code)]
    /// Returns a mutable reference to the deref of this IpcSharedMemory.
    ///
    /// # Safety
    ///
    /// This is safe if there is only one reader/writer on the data. In single process mode breaking invariant causes panics.
    pub unsafe fn deref_mut(&mut self) -> &mut [u8] {
        match &mut self.0 {
            GenericSharedMemoryVariant::Ipc(ipc_shared_memory) => {
                #[expect(unsafe_code)]
                unsafe {
                    ipc_shared_memory.deref_mut()
                }
            },
            GenericSharedMemoryVariant::InProcess(arc) => Arc::get_mut(arc)
                .expect("Arc just created from bytes")
                .as_mut_slice(),
        }
    }
}

/// Sanderling: memory for things of the same size that come one after the other, such as the pictures
/// of a video. What nobody uses any more is used again. New memory for each would be hundreds of
/// megabytes a second, which the system has to clear and to map page by page.
#[derive(Default)]
pub struct GenericSharedMemoryPool(Vec<GenericSharedMemory>);

/// How many can wait to be used again, and how many there can be in all.
const MOST_SPARE: usize = 2;
const MOST_IN_POOL: usize = 8;

impl GenericSharedMemoryPool {
    /// `length` bytes that `fill` writes. It has to write all of them, as they can have an old content.
    pub fn filled<E>(
        &mut self,
        length: usize,
        fill: impl FnOnce(&mut [u8]) -> Result<(), E>,
    ) -> Result<GenericSharedMemory, E> {
        self.0.retain(|memory| memory.len() == length);
        let is_spare = |memory: &GenericSharedMemory| memory.is_only_one() == Some(true);
        let spare: Vec<_> = (0..self.0.len()).filter(|index| is_spare(&self.0[*index])).collect();
        if spare.len() > MOST_SPARE {
            self.0.swap_remove(spare[spare.len() - 1]);
        }
        let mut memory = match spare.first() {
            Some(index) => self.0.swap_remove(*index),
            None => GenericSharedMemory::filled(length, |_| {}),
        };
        // SAFETY: nobody else has it. A process that kept the address can only see what it gets.
        #[expect(unsafe_code)]
        fill(unsafe { memory.deref_mut() })?;
        if memory.is_only_one().is_some() && self.0.len() < MOST_IN_POOL {
            // This one stays, as its pages are mapped already.
            let copy = memory.clone();
            self.0.push(memory);
            return Ok(copy);
        }
        Ok(memory)
    }

    /// Forgets the memory that nobody uses.
    pub fn clear(&mut self) {
        self.0.clear();
    }
}

impl fmt::Debug for GenericSharedMemory {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("GenericSharedMemory").finish()
    }
}

impl Serialize for GenericSharedMemory {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        match &self.0 {
            GenericSharedMemoryVariant::Ipc(memory) => {
                s.serialize_newtype_variant("GenericSharedMemory", 0, "Ipc", memory)
            },
            GenericSharedMemoryVariant::InProcess(arc) => {
                if use_ipc() {
                    return s.serialize_newtype_variant(
                        "GenericSharedMemory",
                        2,
                        "Bytes",
                        &Bytes(arc),
                    );
                }
                // We know everything is in one address-space, so we can "serialize" the receiver by
                // sending a leaked Arc pointer.
                let address = Arc::into_raw(arc.clone()) as *mut Vec<u8> as usize;
                s.serialize_newtype_variant("GenericSharedMemory", 1, "InProcess", &address)
            },
        }
    }
}

/// Written in one piece, and not byte by byte as other lists.
struct Bytes<'a>(&'a [u8]);

impl Serialize for Bytes<'_> {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_bytes(self.0)
    }
}

struct OwnedBytes(Vec<u8>);

impl<'de> Deserialize<'de> for OwnedBytes {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct BytesVisitor;

        impl Visitor<'_> for BytesVisitor {
            type Value = OwnedBytes;

            fn expecting(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
                formatter.write_str("bytes")
            }

            fn visit_bytes<E: Error>(self, bytes: &[u8]) -> Result<OwnedBytes, E> {
                Ok(OwnedBytes(bytes.to_owned()))
            }
        }

        d.deserialize_bytes(BytesVisitor)
    }
}

struct GenericSharedMemoryVisitor {}

impl<'de> serde::de::Visitor<'de> for GenericSharedMemoryVisitor {
    type Value = GenericSharedMemory;

    fn expecting(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
        formatter.write_str("a GenericReceiver variant")
    }

    fn visit_enum<A>(self, data: A) -> Result<Self::Value, A::Error>
    where
        A: serde::de::EnumAccess<'de>,
    {
        #[derive(Deserialize)]
        enum GenericSharedMemoryVariantNames {
            Ipc,
            InProcess,
            Bytes,
        }

        let (variant_name, variant_data): (GenericSharedMemoryVariantNames, _) = data.variant()?;

        match variant_name {
            GenericSharedMemoryVariantNames::Ipc => variant_data
                .newtype_variant::<IpcSharedMemory>()
                .map(|receiver| GenericSharedMemory(GenericSharedMemoryVariant::Ipc(receiver))),
            GenericSharedMemoryVariantNames::Bytes => {
                let OwnedBytes(bytes) = variant_data.newtype_variant()?;
                Ok(GenericSharedMemory(GenericSharedMemoryVariant::InProcess(
                    Arc::new(bytes),
                )))
            },
            GenericSharedMemoryVariantNames::InProcess => {
                if use_ipc() {
                    return Err(serde::de::Error::custom(
                        "Arc data found in multiprocess mode!",
                    ));
                }
                let addr = variant_data.newtype_variant::<usize>()?;
                let ptr = addr as *mut Vec<u8>;
                // SAFETY: We know we are in the same address space as the sender, so we can safely
                // reconstruct the Arc.
                #[expect(unsafe_code)]
                let arc = unsafe { Arc::from_raw(ptr) };
                Ok(GenericSharedMemory(GenericSharedMemoryVariant::InProcess(
                    arc,
                )))
            },
        }
    }
}

impl<'a> Deserialize<'a> for GenericSharedMemory {
    fn deserialize<D>(d: D) -> Result<GenericSharedMemory, D::Error>
    where
        D: Deserializer<'a>,
    {
        d.deserialize_enum(
            "GenericSharedMemory",
            &["Ipc", "InProcess", "Bytes"],
            GenericSharedMemoryVisitor {},
        )
    }
}

#[cfg(test)]
mod single_process_shared_memory_test {
    use std::sync::Arc;

    use ipc_channel::ipc::IpcSharedMemory;

    use super::GenericSharedMemory;
    use crate::generic_channel::{self};

    #[test]
    fn test_ipc() {
        let bytes = vec![0xba; 10];
        let bytes_copy = bytes.clone();
        let shared_memory = GenericSharedMemory(super::GenericSharedMemoryVariant::Ipc(
            IpcSharedMemory::from_bytes(&bytes),
        ));

        let (send, recv) = generic_channel::channel().unwrap();
        send.send(shared_memory).expect("Could not send");
        assert_eq!(recv.recv().unwrap().to_vec(), bytes_copy);
    }

    #[test]
    fn test_inprocess() {
        let bytes = vec![0xba; 10];
        let bytes_copy = bytes.clone();
        let shared_memory = GenericSharedMemory(super::GenericSharedMemoryVariant::InProcess(
            Arc::new(bytes.clone()),
        ));

        let (send, recv) = generic_channel::channel().unwrap();
        send.send(shared_memory).expect("Could not send");
        assert_eq!(recv.recv().unwrap().to_vec(), bytes_copy);
    }
}

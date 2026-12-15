//! The commitment tree: the Merkle Mountain Belt of the crate `merkle-accumulators` over the commitments, with the
//! Poseidon2 node hash of the contract and the circuits, and the membership paths that the compliance circuit checks.

use alloy_primitives::B256;
use ark_ff::PrimeField;
use merkle_accumulators::{MerkleMountainBelt, NodeHasher};

use crate::field::to_bytes;
use crate::hash::{Domain, hash};
use crate::{Error, Fr};

/// The largest path length in the compliance circuit, which covers the newest 2^32 leaves.
pub const MAX_PATH_LENGTH: usize = 67;

/// All leaves of a belt, in their order, with the nodes of its mountains.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Belt {
    belt: MerkleMountainBelt<Poseidon2Hasher>,
}

/// The siblings from a leaf up to the root. The path of an ephemeral resource is empty.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MembershipPath {
    pub siblings: Vec<Sibling>,
}

/// A node next to the path, and whether it is the left child of their parent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sibling {
    pub hash: Fr,
    pub is_left: bool,
}

impl MembershipPath {
    pub fn root(&self, leaf: Fr) -> Fr {
        self.siblings.iter().fold(leaf, |node, sibling| {
            if sibling.is_left {
                node_hash(sibling.hash, node)
            } else {
                node_hash(node, sibling.hash)
            }
        })
    }
}

impl Belt {
    /// Appends the leaves in their order, or returns `Error::Belt` and does not change the belt.
    pub fn append(&mut self, leaves: &[Fr]) -> Result<(), Error> {
        let leaves: Vec<B256> = leaves.iter().map(|&leaf| node(leaf)).collect();
        Ok(self.belt.append(&leaves)?)
    }

    /// The root, or zero for the belt without leaves.
    pub fn root(&self) -> Fr {
        field(&self.belt.root())
    }

    /// The membership path of the leaf at `index`.
    pub fn path(&self, index: usize) -> Result<MembershipPath, Error> {
        let path = self.belt.path(index as u64)?;
        if path.siblings.len() > MAX_PATH_LENGTH {
            return Err(Error::PathTooLong {
                index,
                length: path.siblings.len(),
                max: MAX_PATH_LENGTH,
            });
        }
        Ok(MembershipPath {
            siblings: path
                .siblings
                .iter()
                .map(|sibling| Sibling {
                    hash: field(&sibling.node),
                    is_left: sibling.is_left,
                })
                .collect(),
        })
    }
}

/// The hash of two nodes, which the contract computes as `Poseidon2T4.hash3(9, left, right)`.
pub fn node_hash(left: Fr, right: Fr) -> Fr {
    hash(Domain::BeltNode, &[left, right])
}

/// The node hash of the belt; the leaves and the nodes of a belt are field elements, so `field` keeps each of them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Poseidon2Hasher;

impl NodeHasher for Poseidon2Hasher {
    fn hash_nodes(left: &B256, right: &B256) -> B256 {
        node(node_hash(field(left), field(right)))
    }
}

fn node(value: Fr) -> B256 {
    B256::from(to_bytes(value))
}

/// The field element of a node, reduced as the Poseidon2 hash of the contract reduces its inputs.
fn field(node: &B256) -> Fr {
    Fr::from_be_bytes_mod_order(node.as_slice())
}

// The checker that a compiler would emit from al/intent_logic.al, written by hand. The witness is the derivation: one
// field element for each AL variable, and one boolean for each choice between clauses. Each goal becomes one
// constraint, compiled goal by goal: an integer division of AL keeps a range check, as a compiler without a global
// analysis must emit it. AL values have no fixed width, so no field has an integer type.
use poseidon::poseidon2::Poseidon2;

global TRUE: Field = 1;
global FALSE: Field = 0;

/// A resource value object, flattened to its slots. The atoms `true` and `false` are 1 and 0.
pub struct Resource {
    logic_ref: Field,
    label_ref: Field,
    value_ref: Field,
    quantity: Field,
    nonce: Field,
    nullifier_key_commitment: Field,
    is_ephemeral: Field,
    rand_seed: Field,
}

pub struct Terms {
    want_logic_ref: Field,
    want_label_ref: Field,
    want_value_ref: Field,
    want_quantity: Field,
    receiver_nullifier_key_commitment: Field,
    want_rand_seed: Field,
}

/// The variables of one call of `commitment`, and its clause of `ephemeral_field`.
pub struct CommitmentCall {
    rcm: Field,
    ephemeral: Field,
    ephemeral_clause: bool,
    commitment: Field,
}

/// The variables of one call of `nullifier`.
pub struct NullifierCall {
    key_commitment: Field,
    psi: Field,
    commitment: CommitmentCall,
}

/// The variables of one level of `climb`; `bit` also chooses the clause of `ordered`.
pub struct ClimbCall {
    bit: Field,
    next: Field,
    left: Field,
    right: Field,
    parent: Field,
}

pub struct Derivation {
    consumed_clause: bool,
    intent: Resource,
    nullifier_key: Field,
    terms: Terms,
    created: Resource,
    siblings: [Field; 3],
    index: Field,
    nullifier: NullifierCall,
    terms_hash: Field,
    created_commitment: CommitmentCall,
    climbs: [ClimbCall; 3],
}

fn main(
    tag: pub Field,
    is_consumed: pub bool,
    action_tree_root: pub Field,
    app_data_hash: pub Field,
    d: Derivation,
) {
    let _ = app_data_hash;
    // intent_logic: clause 1 needs `is_consumed` false, clause 2 needs it true and its body.
    assert(is_consumed as Field == if d.consumed_clause { TRUE } else { FALSE });
    if d.consumed_clause {
        nullifier(d.intent, d.nullifier_key, d.nullifier, tag);
        assert(d.terms_hash == terms_hash(d.terms));
        assert(d.intent.label_ref == d.terms_hash);
        assert(d.intent.quantity == 1);
        commitment(d.created, d.created_commitment);
        root(
            d.index,
            d.siblings,
            d.climbs,
            d.created_commitment.commitment,
            action_tree_root,
        );
        fills(d.created, d.terms);
    }
}

fn hash<let N: u32>(inputs: [Field; N]) -> Field {
    Poseidon2::hash(inputs, N)
}

fn ephemeral_field(r: Resource, ephemeral: Field, clause: bool) {
    assert(ephemeral == if clause { 1 } else { 0 });
    assert(r.is_ephemeral == if clause { TRUE } else { FALSE });
}

fn commitment(r: Resource, c: CommitmentCall) {
    assert(c.rcm == hash([4, r.rand_seed, r.nonce]));
    ephemeral_field(r, c.ephemeral, c.ephemeral_clause);
    assert(
        c.commitment
            == hash([
                1,
                r.logic_ref,
                r.label_ref,
                r.value_ref,
                r.quantity,
                r.nonce,
                r.nullifier_key_commitment,
                c.ephemeral,
                c.rcm,
            ]),
    );
}

fn nullifier(r: Resource, key: Field, n: NullifierCall, nullifier: Field) {
    assert(n.key_commitment == hash([3, key]));
    assert(r.nullifier_key_commitment == n.key_commitment);
    assert(n.psi == hash([5, r.rand_seed, r.nonce]));
    commitment(r, n.commitment);
    assert(nullifier == hash([2, key, r.nonce, n.psi, n.commitment.commitment]));
}

fn terms_hash(t: Terms) -> Field {
    hash([
        10,
        t.want_logic_ref,
        t.want_label_ref,
        t.want_value_ref,
        t.want_quantity,
        t.receiver_nullifier_key_commitment,
        t.want_rand_seed,
    ])
}

fn root(index: Field, siblings: [Field; 3], climbs: [ClimbCall; 3], leaf: Field, root: Field) {
    let mut node = leaf;
    let mut current = index;
    for level in 0..3 {
        let c = climbs[level];
        // = Bit (rem Index 2), = Next (/ Index 2): the integer division of AL, with the range check that keeps it one.
        assert(current == 2 * c.next + c.bit);
        c.next.assert_max_bit_size::<253>();
        // ordered: clause 1 for bit 0, clause 2 for bit 1.
        assert(c.bit * (c.bit - 1) == 0);
        if c.bit == 0 {
            assert((c.left == node) & (c.right == siblings[level]));
        } else {
            assert((c.left == siblings[level]) & (c.right == node));
        }
        assert(c.parent == hash([8, c.left, c.right]));
        node = c.parent;
        current = c.next;
    }
    // climb: the base clause `| _Self Node 0 [] Node |`.
    assert(current == 0);
    assert(node == root);
}

fn fills(r: Resource, t: Terms) {
    assert(r.logic_ref == t.want_logic_ref);
    assert(r.label_ref == t.want_label_ref);
    assert(r.value_ref == t.want_value_ref);
    assert(r.quantity == t.want_quantity);
    assert(r.nullifier_key_commitment == t.receiver_nullifier_key_commitment);
    assert(r.is_ephemeral == FALSE);
    assert(r.rand_seed == t.want_rand_seed);
}

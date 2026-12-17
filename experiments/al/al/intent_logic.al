@resource
#{
  super => value,
  ivars => [
    #{name => logic_ref},
    #{name => label_ref},
    #{name => value_ref},
    #{name => quantity},
    #{name => nonce},
    #{name => nullifier_key_commitment},
    #{name => is_ephemeral},
    #{name => rand_seed}
  ]
}.

@terms
#{
  super => value,
  ivars => [
    #{name => want_logic_ref},
    #{name => want_label_ref},
    #{name => want_value_ref},
    #{name => want_quantity},
    #{name => receiver_nullifier_key_commitment},
    #{name => want_rand_seed}
  ]
}.

@action_tree_path
#{super => value, ivars => [#{name => siblings}, #{name => index}]}.

@logic_instance
#{
  super => value,
  ivars => [
    #{name => tag},
    #{name => is_consumed},
    #{name => action_tree_root},
    #{name => app_data_hash}
  ]
}.

@intent_witness
#{
  super => value,
  ivars => [
    #{name => intent},
    #{name => nullifier_key},
    #{name => terms},
    #{name => created},
    #{name => created_path}
  ]
}.

resource >> ephemeral_field
| Self 1 |
get Self is_ephemeral true.

resource >> ephemeral_field
| Self 0 |
get Self is_ephemeral false.

resource >> commitment
| Self Commitment |
get Self rand_seed RandSeed,
get Self nonce Nonce,
poseidon2 [4, RandSeed, Nonce] Rcm,
get Self logic_ref LogicRef,
get Self label_ref LabelRef,
get Self value_ref ValueRef,
get Self quantity Quantity,
get Self nullifier_key_commitment KeyCommitment,
ephemeral_field Self Ephemeral,
poseidon2 [1, LogicRef, LabelRef, ValueRef, Quantity, Nonce, KeyCommitment, Ephemeral, Rcm] Commitment.

resource >> nullifier
| Self NullifierKey Nullifier |
poseidon2 [3, NullifierKey] KeyCommitment,
get Self nullifier_key_commitment KeyCommitment,
get Self rand_seed RandSeed,
get Self nonce Nonce,
poseidon2 [5, RandSeed, Nonce] Psi,
commitment Self Commitment,
poseidon2 [2, NullifierKey, Nonce, Psi, Commitment] Nullifier.

resource >> fills
| Self Terms |
get Terms want_logic_ref LogicRef,
get Self logic_ref LogicRef,
get Terms want_label_ref LabelRef,
get Self label_ref LabelRef,
get Terms want_value_ref ValueRef,
get Self value_ref ValueRef,
get Terms want_quantity Quantity,
get Self quantity Quantity,
get Terms receiver_nullifier_key_commitment KeyCommitment,
get Self nullifier_key_commitment KeyCommitment,
get Self is_ephemeral false,
get Terms want_rand_seed RandSeed,
get Self rand_seed RandSeed.

terms >> terms_hash
| Self Hash |
get Self want_logic_ref LogicRef,
get Self want_label_ref LabelRef,
get Self want_value_ref ValueRef,
get Self want_quantity Quantity,
get Self receiver_nullifier_key_commitment KeyCommitment,
get Self want_rand_seed RandSeed,
poseidon2 [10, LogicRef, LabelRef, ValueRef, Quantity, KeyCommitment, RandSeed] Hash.

action_tree_path >> root
| Self Leaf Root |
get Self siblings Siblings,
get Self index Index,
climb Self Leaf Index Siblings Root.

action_tree_path >> climb
| _Self Node 0 [] Node |.

action_tree_path >> climb
| Self Node Index [Sibling . Siblings] Root |
= Bit (rem Index 2),
= Next (/ Index 2),
ordered Self Bit Node Sibling Left Right,
poseidon2 [8, Left, Right] Parent,
climb Self Parent Next Siblings Root.

action_tree_path >> ordered
| _Self 0 Node Sibling Node Sibling |.

action_tree_path >> ordered
| _Self 1 Node Sibling Sibling Node |.

logic_instance >> intent_logic
| Self _Witness |
get Self is_consumed false.

logic_instance >> intent_logic
| Self Witness |
get Self is_consumed true,
get Self tag Tag,
get Self action_tree_root Root,
get Witness intent Intent,
get Witness nullifier_key NullifierKey,
nullifier Intent NullifierKey Tag,
get Witness terms Terms,
terms_hash Terms TermsHash,
get Intent label_ref TermsHash,
get Intent quantity 1,
get Witness created Created,
commitment Created Commitment,
get Witness created_path Path,
root Path Commitment Root,
fills Created Terms.

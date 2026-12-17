@public_key
#{super => value, ivars => [#{name => x}, #{name => y}]}.

@token_witness
#{
  super => value,
  ivars => [
    #{name => token},
    #{name => nullifier_key},
    #{name => signer},
    #{name => signature}
  ]
}.

public_key >> key_hash
| Self Hash |
get Self x X,
get Self y Y,
= XHigh (/ X 340282366920938463463374607431768211456),
= XLow (rem X 340282366920938463463374607431768211456),
= YHigh (/ Y 340282366920938463463374607431768211456),
= YLow (rem Y 340282366920938463463374607431768211456),
poseidon2 [11, XHigh, XLow, YHigh, YLow] Hash.

public_key >> signs
| Self [R, S] Message |
<= S 57896044605178124381348723474703786764998477612067880171211129530534256022184,
get Self x X,
get Self y Y,
p256_verify [X, Y, R, S, Message] true.

resource >> signer_ref
| Self KeyHash |
get Self is_ephemeral true,
get Self label_ref KeyHash.

resource >> signer_ref
| Self KeyHash |
get Self is_ephemeral false,
get Self value_ref KeyHash.

token_witness >> authorises
| _Self Token _Root |
get Token quantity 0.

token_witness >> authorises
| Self Token Root |
get Token quantity Quantity,
dif Quantity 0,
get Self signer Signer,
key_hash Signer KeyHash,
signer_ref Token KeyHash,
get Self signature Signature,
signs Signer Signature Root.

logic_instance >> token_logic
| Self _Witness |
get Self is_consumed false.

logic_instance >> token_logic
| Self Witness |
get Self is_consumed true,
get Self tag Tag,
get Self action_tree_root Root,
get Witness token Token,
get Witness nullifier_key NullifierKey,
nullifier Token NullifierKey Tag,
authorises Witness Token Root.

list >> of_kind
| [] _Kind [] |.

list >> of_kind
| [R . Rest] [LogicRef, LabelRef] [R . Owned] |
get R logic_ref LogicRef,
get R label_ref LabelRef,
of_kind Rest [LogicRef, LabelRef] Owned.

list >> of_kind
| [R . Rest] Kind Owned |
get R logic_ref LogicRef,
get R label_ref LabelRef,
dif [LogicRef, LabelRef] Kind,
of_kind Rest Kind Owned.

list >> largest_first
| [] [] |.

list >> largest_first
| [R . Rest] Sorted |
largest_first Rest SortedRest,
insert_by_quantity SortedRest R Sorted.

list >> insert_by_quantity
| [] R [R] |.

list >> insert_by_quantity
| [H . T] R [R, H . T] |
get R quantity Quantity,
get H quantity HeadQuantity,
>= Quantity HeadQuantity.

list >> insert_by_quantity
| [H . T] R [H . Sorted] |
get R quantity Quantity,
get H quantity HeadQuantity,
< Quantity HeadQuantity,
insert_by_quantity T R Sorted.

list >> covers
| _Candidates Need [] 0 |
<= Need 0.

list >> covers
| [R . Rest] Need [R . Selected] Sum |
> Need 0,
get R quantity Quantity,
= Remaining (- Need Quantity),
covers Rest Remaining Selected RestSum,
= Sum (+ Quantity RestSum).

list >> covers
| [_R . Rest] Need Selected Sum |
> Need 0,
covers Rest Need Selected Sum.

list >> select
| Candidates Kind Need Selected Change |
of_kind Candidates Kind Owned,
largest_first Owned Sorted,
covers Sorted Need Selected Sum,
= Change (- Sum Need).

list >> quantities
| [] [] |.

list >> quantities
| [R . Rest] [Quantity . Quantities] |
get R quantity Quantity,
quantities Rest Quantities.

list >> balances
| Spends Outputs Fee |
quantities Spends SpendQuantities,
sum SpendQuantities Consumed,
quantities Outputs OutputQuantities,
sum OutputQuantities Created,
= Consumed (+ Created Fee).

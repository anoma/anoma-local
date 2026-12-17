@coin
#{super => value, ivars => [#{name => kind}, #{name => quantity}, #{name => owner}]}.

@limit_order
#{
  super => value,
  ivars => [
    #{name => give_kind},
    #{name => give_max},
    #{name => want_kind},
    #{name => price_num},
    #{name => price_den},
    #{name => owner}
  ]
}.

@bid
#{super => value, ivars => [#{name => bidder}, #{name => amount}]}.

@auction
#{super => value, ivars => [#{name => reserve}]}.

@credential
#{super => value, ivars => [#{name => issuer}, #{name => holder}, #{name => claim}]}.

@gated_order
#{
  super => value,
  ivars => [
    #{name => want_kind},
    #{name => want_quantity},
    #{name => issuer},
    #{name => claim}
  ]
}.

limit_order >> fills
| Self Given Received Rest |
get Self give_kind GiveKind,
get Self want_kind WantKind,
get Self give_max Max,
get Self price_num Num,
get Self price_den Den,
get Self owner Owner,
get Given kind GiveKind,
get Given quantity G,
get Received kind WantKind,
get Received quantity W,
get Received owner Owner,
> G 0,
<= G Max,
= Paid (* W Den),
= Asked (* G Num),
>= Paid Asked,
remainder Self G Rest.

limit_order >> remainder
| Self G filled |
get Self give_max G.

limit_order >> remainder
| Self G Rest |
get Self give_max Max,
< G Max,
= RestMax (- Max G),
get Rest give_max RestMax,
same_terms Self Rest.

limit_order >> same_terms
| Self Other |
get Self give_kind GiveKind,
get Other give_kind GiveKind,
get Self want_kind WantKind,
get Other want_kind WantKind,
get Self price_num Num,
get Other price_num Num,
get Self price_den Den,
get Other price_den Den,
get Self owner Owner,
get Other owner Owner.

list >> at_most
| [] _Amount |.

list >> at_most
| [Bid . Bids] Amount |
get Bid amount A,
<= A Amount,
at_most Bids Amount.

auction >> winner
| Self Bids Winner |
get Self reserve Reserve,
member Bids Winner,
get Winner amount Amount,
>= Amount Reserve,
at_most Bids Amount.

gated_order >> accepts
| Self Counterparty Credential Received |
get Self issuer Issuer,
get Self claim Claim,
get Credential issuer Issuer,
get Credential claim Claim,
get Credential holder Counterparty,
get Self want_kind Kind,
get Self want_quantity Quantity,
get Received kind Kind,
get Received quantity Quantity.

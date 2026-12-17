list >> subset
| [] [] |.

list >> subset
| [S . Rest] [S . Chosen] |
subset Rest Chosen.

list >> subset
| [_S . Rest] Chosen |
subset Rest Chosen.

list >> part
| [Kind, Quantity] Kind Quantity |.

list >> part
| [Other, _Quantity] Kind 0 |
dif Other Kind.

list >> order_net
| [Give, GiveQuantity, Want, WantQuantity] Kind Net |
part [Give, GiveQuantity] Kind Given,
part [Want, WantQuantity] Kind Wanted,
= Net (- Given Wanted).

list >> net
| [] _Kind 0 |.

list >> net
| [Order . Rest] Kind Net |
order_net Order Kind OrderNet,
net Rest Kind RestNet,
= Net (+ OrderNet RestNet).

list >> balanced_in
| [] _All |.

list >> balanced_in
| [[_Give, _GiveQuantity, Want, _WantQuantity] . Rest] All |
net All Want Net,
>= Net 0,
balanced_in Rest All.

list >> balanced
| Submissions Chosen |
subset Submissions Chosen,
dif Chosen [],
flatten Chosen Orders,
balanced_in Orders Orders.

list >> choose
| Submissions Best |
findall Chosen Matches {balanced Submissions Chosen},
max_by Matches length Best.

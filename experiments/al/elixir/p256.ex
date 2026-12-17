# ECDSA over P-256 as the token logic checks it: a signature over the SHA-256 hash of the 32 big-endian bytes of the
# message, as keriox signs. AL calls it as the native `p256_verify [X, Y, R, S, Message] Valid`.
defmodule AnomaLocal.P256 do
  def verify([x, y, r, s, message]) do
    signature = :public_key.der_encode(:"ECDSA-Sig-Value", {:"ECDSA-Sig-Value", r, s})
    :crypto.verify(:ecdsa, :sha256, <<message::256>>, signature, [<<4, x::256, y::256>>, :secp256r1])
  end
end

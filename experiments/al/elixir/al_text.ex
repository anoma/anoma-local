# Writes host values as AL terms, and the objects of the intent logic as AL goals.
defmodule AnomaLocal.AlText do
  def term(true), do: "true"
  def term(false), do: "false"
  def term(n) when is_integer(n), do: Integer.to_string(n)
  def term(list) when is_list(list), do: "[" <> Enum.map_join(list, ", ", &term/1) <> "]"

  def term(map) when is_map(map),
    do: "#\{" <> Enum.map_join(Enum.sort(map), ", ", fn {k, v} -> "#{k} => #{term(v)}" end) <> "}"

  def objects(i) do
    """
    new resource #{term(i.intent)} Intent,
    new terms #{term(i.terms)} Terms,
    new resource #{term(i.created)} Created,
    new action_tree_path #{term(i.created_path)} Path,
    new intent_witness \#{intent => Intent, nullifier_key => #{i.nullifier_key}, terms => Terms, created => Created, created_path => Path} Witness,
    new logic_instance \#{tag => #{i.tag}, is_consumed => #{term(i.is_consumed)}, action_tree_root => #{i.action_tree_root}, app_data_hash => #{i.app_data_hash}} Instance
    """
  end

  def check(i), do: objects(i) <> ",\nintent_logic Instance Witness."
end

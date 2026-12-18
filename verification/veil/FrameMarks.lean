module

public import Veil

set_option veil.smt.trust false

veil module FrameMarks

enum Phase = {pending, running, succeeded, failed, skipped, waiting, asking, cancelled}
enum Address = {present, missing}
individual address : Address
individual live : Phase
individual prior : Phase
individual request : Phase
individual accepted : Bool

#gen_state

after_init {
  address := present
  live := pending
  prior := pending
  request := pending
  accepted := true
}

action mark (atIndex : Address) (wanted : Phase) {
  let old := live
  address := atIndex
  prior := old
  request := wanted
  if atIndex = present ∧ (old = wanted ∨
      (old = pending ∧ (wanted = running ∨ wanted = succeeded ∨ wanted = failed ∨ wanted = skipped ∨ wanted = cancelled)) ∨
      (old = running ∧ (wanted = succeeded ∨ wanted = failed ∨ wanted = skipped ∨ wanted = waiting ∨ wanted = asking ∨ wanted = cancelled)) ∨
      ((old = waiting ∨ old = asking) ∧ wanted = running) ∨
      (old = succeeded ∧ wanted = pending)) then
    live := wanted
    accepted := true
  else
    accepted := false
}

safety [accepted_target] accepted → live = request
safety [refusal_preserves_state] ¬accepted → live = prior
safety [terminal_mark] (prior = failed ∨ prior = skipped ∨ prior = cancelled) → live = prior
safety [repeat_reentry] address = present ∧ prior = succeeded → (accepted ↔ request = succeeded ∨ request = pending)
safety [missing_refusal] address = missing → ¬accepted
termination false

#gen_spec
#check_invariants
#model_check interpreted {} {} (sequential := true)

def rows : IO Unit := do
  let phases := Veil.Enumeration.allValues (α := Phase_IndT)
  for index in Veil.Enumeration.allValues (α := Address_IndT) do
    for before in phases do
      for wanted in phases do
        let initial : State (FieldConcreteType Phase_IndT Address_IndT) :=
          { address := .present, live := before, prior := before, request := before, accepted := true }
        let [.success () after] :=
            __veil_exec_action% {} {} initial (mark.ext index wanted)
          | throw (IO.userError "mark did not have exactly one successful execution")
        unless after.address == index && after.prior == before && after.request == wanted do
          throw (IO.userError "mark recorded the wrong operation")
        let owner := if index == .present then "Frame" else "FrameMissingStep"
        let outcome := if after.accepted then "Ok" else if index == .missing then "OutOfBounds" else "Invalid"
        IO.println (String.intercalate "\t" ["Step", owner, (reprStr before).capitalize,
          (reprStr wanted).capitalize, outcome, (reprStr after.live).capitalize])

#eval rows

end FrameMarks

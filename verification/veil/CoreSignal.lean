module

public import Veil

set_option veil.smt.trust false

veil module CoreSignal

enum Program = {ask, wait, action_call, clean, secret, missing}
enum Mark = {absent, pending, running, asking, waiting, succeeded, failed}
enum Outcome = {idle, advanced, asking_input, waiting_timer, awaiting_action, clean_value, secret_value, missing_slot}
individual program : Program
individual first : Mark
individual last : Mark
individual outcome : Outcome
individual second : Bool
individual done : Bool
individual probed : Bool
individual refused : Bool

#gen_state

after_init {
  program := ask
  first := pending
  last := absent
  outcome := idle
  second := false
  done := false
  probed := false
  refused := false
}

action dispatch (choice : Program) {
  if done then
    probed := true
    if last = succeeded ∨ last = failed then
      refused := true
  else
    if second then
      if program = missing then
        outcome := missing_slot
        last := failed
      else
        if program = secret then
          outcome := secret_value
        else
          outcome := clean_value
        last := succeeded
      done := true
    else
      program := choice
      if choice = ask then
        first := asking
        outcome := asking_input
        done := true
      else
        if choice = wait then
          first := waiting
          outcome := waiting_timer
          done := true
        else
          if choice = action_call then
            first := running
            last := pending
            outcome := awaiting_action
            done := true
          else
            outcome := advanced
            first := succeeded
            last := pending
            second := true
}

safety [terminal_probe] refused ↔ (probed ∧ second)
safety [probe_after_stop] probed → done
safety [terminal_target] (done ∧ second) ↔ (last = succeeded ∨ last = failed)
safety [advance_once] second ↔ first = succeeded
safety [finish_path] second ↔ (program = missing ∨ program = clean ∨ program = secret)
safety [unfinished] ¬done ↔ (outcome = idle ∨ outcome = advanced)
safety [ask_suspends] outcome = asking_input ↔ first = asking
safety [wait_suspends] outcome = waiting_timer ↔ first = waiting
safety [action_running] outcome = awaiting_action ↔ first = running
safety [missing_failure] (done ∧ program = missing) ↔ (outcome = missing_slot ∧ last = failed)
safety [secret_finish] (done ∧ program = secret) ↔ (outcome = secret_value ∧ last = succeeded)
safety [clean_finish] (done ∧ program = clean) ↔ (outcome = clean_value ∧ last = succeeded)
termination false

#gen_spec
#check_invariants
#model_check interpreted {} {} (sequential := true)

def programName (value : Program_IndT) : String :=
  match value with
  | .ask => "Ask"
  | .action_call => "Do"
  | .wait => "Wait"
  | .clean => "FinishClean"
  | .missing => "FinishMissing"
  | .secret => "FinishSecret"

def signalName (value : Outcome_IndT) : String :=
  match value with
  | .idle => "Idle"
  | .advanced => "Continue"
  | .asking_input => "AwaitingAsk"
  | .waiting_timer => "AwaitingWait"
  | .awaiting_action => "AwaitingAction"
  | .clean_value => "Finished77Clean"
  | .secret_value => "Finished77Secret"
  | .missing_slot => "Missing0"

def rows : IO Unit := do
  for choice in Veil.Enumeration.allValues (α := Program_IndT) do
    let mut live : State (FieldConcreteType Program_IndT Mark_IndT Outcome_IndT) :=
      { program := .ask, first := .pending, last := .absent, outcome := .idle, second := false, done := false, probed := false, refused := false }
    for turn in [0:3] do
      if live.probed then break
      let [.success () after] := __veil_exec_action% {} {} live (dispatch.ext choice)
        | throw (IO.userError "dispatch requires exactly one successful outcome")
      let count := if after.last == .succeeded then "2" else if after.first == .succeeded then "1" else "0"
      let tail := if after.last == .absent then "-" else (reprStr after.last).capitalize
      IO.println (String.intercalate "|" [programName after.program, toString turn, if live.second then "1" else "0",
        if after.refused then "Invalid" else signalName after.outcome, if after.second then "1" else "0", count, (reprStr after.first).capitalize, tail])
      live := after
    unless live.probed do throw (IO.userError "dispatch did not probe the stopped frame")

#eval rows

end CoreSignal

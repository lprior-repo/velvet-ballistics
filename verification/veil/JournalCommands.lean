module

public import Veil

set_option veil.smt.trust false

veil module JournalCommands

enum Lifecycle = {pending, active, waiting_answer, cancelled, failed, completed}
enum Command = {answer, cancel, resume, retry}
enum Outcome = {append_answered, append_cancelled, append_resumed, append_retried, duplicate, stale, invalid}
individual current : Lifecycle
individual prior : Lifecycle
individual command : Command
individual outcome : Outcome
individual accepted : Bool

#gen_state

after_init {
  current := pending
  prior := pending
  command := answer
  outcome := invalid
  accepted := false
}

action decide (old : Lifecycle) (requested : Command) {
  prior := old
  current := old
  command := requested
  accepted := false
  outcome := invalid
  if requested = answer then
    if old = waiting_answer then
      current := active
      outcome := append_answered
      accepted := true
    else
      if old = completed then
        outcome := duplicate
      else
        if old ≠ pending then
          outcome := stale
  if requested = cancel then
    if old = active ∨ old = waiting_answer then
      current := cancelled
      outcome := append_cancelled
      accepted := true
    else
      if old = cancelled then
        outcome := duplicate
      if old = completed then
        outcome := stale
  if requested = retry ∧ old = failed then
    current := active
    outcome := append_retried
    accepted := true
  if (requested = resume ∨ requested = retry) ∧ old = active then
    outcome := duplicate
  if ((requested = resume ∨ requested = retry) ∧ old = completed) ∨
      ((requested = resume ∨ requested = retry) ∧ old = cancelled) then
    outcome := stale
}

safety [accepted_has_append] accepted ↔ (outcome = append_answered ∨ outcome = append_cancelled ∨ outcome = append_resumed ∨ outcome = append_retried)
safety [refusal_preserves_state] ¬accepted → current = prior
safety [append_answered_target] outcome = append_answered → prior = waiting_answer ∧ command = answer ∧ current = active
safety [append_cancelled_target] outcome = append_cancelled → (prior = active ∨ prior = waiting_answer) ∧ command = cancel ∧ current = cancelled
safety [resume_never_appends] command = resume → ¬accepted ∧ outcome ≠ append_resumed
safety [append_retried_target] outcome = append_retried → prior = failed ∧ command = retry ∧ current = active
safety [duplicate_target] outcome = duplicate → (prior = completed ∧ command = answer) ∨ (prior = cancelled ∧ command = cancel) ∨ (prior = active ∧ (command = resume ∨ command = retry))
safety [stale_target] outcome = stale → (command = answer ∧ (prior = active ∨ prior = cancelled ∨ prior = failed)) ∨ (command = cancel ∧ prior = completed) ∨ (command = resume ∧ (prior = cancelled ∨ prior = completed)) ∨ (command = retry ∧ (prior = cancelled ∨ prior = completed))
safety [invalid_target] outcome = invalid → (prior = pending ∧ (command = answer ∨ command = cancel ∨ command = resume ∨ command = retry)) ∨ (command = cancel ∧ prior = failed) ∨ (command = resume ∧ (prior = waiting_answer ∨ prior = failed)) ∨ (command = retry ∧ prior = waiting_answer)
safety [completed_terminal] prior = completed → current = completed
safety [cancelled_terminal] prior = cancelled → ¬accepted ∧ current = cancelled
safety [cancelled_resume_stale] prior = cancelled ∧ command = resume → outcome = stale
safety [waiting_resume_invalid] prior = waiting_answer ∧ command = resume → outcome = invalid
safety [answer_reactivates] prior = waiting_answer ∧ command = answer → accepted ∧ current = active
termination false

#gen_spec
#check_invariants
#model_check interpreted {} {} (sequential := true)

def lifecycleName (value : Lifecycle_IndT) : String :=
  if value == .waiting_answer then "WaitingAnswer" else (reprStr value).capitalize

def outcomeName (value : Outcome_IndT) : String :=
  match value with
  | .append_answered => "AppendRunAnswered"
  | .append_cancelled => "AppendRunCancelled"
  | .append_resumed => "AppendRunResumed"
  | .append_retried => "AppendRunRetried"
  | .duplicate => "Duplicate"
  | .stale => "Stale"
  | .invalid => "Invalid"

def rows : IO Unit := do
  for before in Veil.Enumeration.allValues (α := Lifecycle_IndT) do
    for requested in Veil.Enumeration.allValues (α := Command_IndT) do
      let initial : State (FieldConcreteType Lifecycle_IndT Command_IndT Outcome_IndT) :=
        { current := before, prior := before, command := requested, outcome := .invalid, accepted := false }
      let [.success () after] :=
          __veil_exec_action% {} {} initial (decide.ext before requested)
        | throw (IO.userError "decide did not have exactly one successful execution")
      unless after.prior == before && after.command == requested do
        throw (IO.userError "decide recorded the wrong command")
      IO.println (String.intercalate "\t" ["Journal", "Lifecycle", lifecycleName before,
        (reprStr requested).capitalize, outcomeName after.outcome, lifecycleName after.current])

#eval rows

end JournalCommands

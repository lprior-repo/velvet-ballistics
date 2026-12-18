module

public import Veil

set_option veil.smt.trust false

veil module RuntimeOwners

enum Owner = {checked_out, installed, missing, terminal}
enum RuntimeValue = {v_initial, none_state, v_resumable, v_resuming, v_running}
enum Operation = {await_action, await_timer, drive_continue, drive_finished, fail_clear, failed, initial, resumable, resume, resume_rollback, resuming, running, submit, terminal_remove}
enum Result = {ok, not_found, already_exists, terminal_split}
individual owner : Owner
individual priorOwner : Owner
individual live : RuntimeValue
individual priorLive : RuntimeValue
individual operation : Operation
individual result : Result

#gen_state

after_init {
  owner := *
  priorOwner := owner
  if owner = missing ∨ owner = terminal then
    live := none_state
  else
    live := *
  priorLive := live
  operation := failed
  result := terminal_split
}

action dispatch (requested : Operation) {
  priorOwner := owner
  priorLive := live
  operation := requested
  result := not_found
  if requested = fail_clear ∨ requested = drive_finished ∨ requested = terminal_remove then
    result := ok
  else
    if requested = failed then
      result := terminal_split
    else
      if owner = missing then
        result := not_found
      else
        if owner = terminal then
          result := already_exists
        else
          result := ok
  if result = ok then
    if requested = initial ∨ requested = submit then
      live := v_initial
    else
      if requested = running ∨ requested = drive_continue then
        live := v_running
      else
        if requested = resuming ∨ requested = resume then
          live := v_resuming
        else
          if requested = fail_clear ∨ requested = drive_finished ∨ requested = terminal_remove then
            live := none_state
          else
            live := v_resumable
}

safety [owner_stable] owner = priorOwner
safety [refusal_preserves_state] result ≠ ok → live = priorLive
safety [checked_out_owner_retained] priorOwner = checked_out → owner = checked_out
safety [clear_results] (operation = fail_clear ∨ operation = drive_finished ∨ operation = terminal_remove) → result = ok ∧ live = none_state
safety [failed_terminal_split] operation = failed → result = terminal_split ∧ live = priorLive
safety [missing_results] priorOwner = missing →
  ((operation = fail_clear ∨ operation = drive_finished ∨ operation = terminal_remove) → result = ok ∧ live = none_state) ∧
  (operation = failed → result = terminal_split ∧ live = priorLive) ∧
  (operation ≠ fail_clear ∧ operation ≠ drive_finished ∧ operation ≠ terminal_remove ∧ operation ≠ failed → result = not_found ∧ live = priorLive)
safety [terminal_results] priorOwner = terminal →
  ((operation = fail_clear ∨ operation = drive_finished ∨ operation = terminal_remove) → result = ok ∧ live = none_state) ∧
  (operation = failed → result = terminal_split ∧ live = priorLive) ∧
  (operation ≠ fail_clear ∧ operation ≠ drive_finished ∧ operation ≠ terminal_remove ∧ operation ≠ failed → result = already_exists ∧ live = priorLive)
safety [owned_results] (priorOwner = checked_out ∨ priorOwner = installed) →
  ((operation = fail_clear ∨ operation = drive_finished ∨ operation = terminal_remove) → result = ok ∧ live = none_state) ∧
  (operation = failed → result = terminal_split ∧ live = priorLive) ∧
  (operation ≠ fail_clear ∧ operation ≠ drive_finished ∧ operation ≠ terminal_remove ∧ operation ≠ failed → result = ok)
safety [accepted_target] result = ok →
  ((operation = initial ∨ operation = submit) → live = v_initial) ∧
  ((operation = running ∨ operation = drive_continue) → live = v_running) ∧
  (operation = resumable → live = v_resumable) ∧
  ((operation = resuming ∨ operation = resume) → live = v_resuming) ∧
  ((operation = fail_clear ∨ operation = drive_finished ∨ operation = terminal_remove) → live = none_state) ∧
  ((operation = await_action ∨ operation = await_timer ∨ operation = resume_rollback) → live = v_resumable)
termination false

#gen_spec
#check_invariants
#model_check interpreted {} {} (sequential := true)

def ownerName (value : Owner_IndT) : String :=
  match value with
  | .missing => "Missing"
  | .installed => "Installed"
  | .checked_out => "CheckedOut"
  | .terminal => "Terminal"

def runtimeValueName (value : RuntimeValue_IndT) : String :=
  match value with
  | .none_state => "None"
  | .v_initial => "Initial"
  | .v_running => "Running"
  | .v_resumable => "Resumable"
  | .v_resuming => "Resuming"

def operationName (value : Operation_IndT) : String :=
  match value with
  | .initial => "Initial"
  | .running => "Running"
  | .resumable => "Resumable"
  | .resuming => "Resuming"
  | .failed => "Failed"
  | .submit => "Submit"
  | .resume => "Resume"
  | .resume_rollback => "ResumeRollback"
  | .drive_continue => "DriveContinue"
  | .await_action => "AwaitAction"
  | .await_timer => "AwaitTimer"
  | .fail_clear => "Fail"
  | .drive_finished => "DriveFinished"
  | .terminal_remove => "TerminalRemove"

def resultName (value : Result_IndT) : String :=
  match value with
  | .ok => "Ok"
  | .not_found => "NotFound"
  | .already_exists => "AlreadyExists"
  | .terminal_split => "TerminalSplit"

def emitRow (who : Owner_IndT) (old : RuntimeValue_IndT) (requested : Operation_IndT) : IO Unit := do
  let initial : State (FieldConcreteType Owner_IndT RuntimeValue_IndT Operation_IndT Result_IndT) :=
    { owner := who
      priorOwner := who
      live := old
      priorLive := old
      operation := requested
      result := .not_found }
  let [.success () after] :=
      __veil_exec_action% {} {} initial (dispatch.ext requested)
    | throw (IO.userError "dispatch did not have exactly one successful execution")
  unless after.owner == who && after.priorOwner == who && after.priorLive == old &&
      after.operation == requested do
    throw (IO.userError "dispatch recorded the wrong runtime owner or operation")
  IO.println (String.intercalate "\t" ["Shard", ownerName who, runtimeValueName old,
    operationName requested, resultName after.result, runtimeValueName after.live])

def rows : IO Unit := do
  for who in Veil.Enumeration.allValues (α := Owner_IndT) do
    for before in Veil.Enumeration.allValues (α := RuntimeValue_IndT) do
      if who == .missing || who == .terminal then
        if before == .none_state then
          for requested in Veil.Enumeration.allValues (α := Operation_IndT) do
            emitRow who before requested
      else
        for requested in Veil.Enumeration.allValues (α := Operation_IndT) do
          emitRow who before requested

#eval rows

end RuntimeOwners

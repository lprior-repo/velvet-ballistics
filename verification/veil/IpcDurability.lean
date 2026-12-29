/- Standalone Lean 4, not Veil. From verification/veil run:
   lean -DwarningAsError=true IpcDurability.lean
   Safety projection of specs/tla/IpcDurability.tla. Both command labels have
   identical transitions. Network and socket differ only in delivery of the
   submit response, not in Result or durability. No transport or WF proof. -/
namespace IpcDurability

inductive Row where
  | accepted | budget | compatibility | origin | started | answer42 | succeeded
  | cancelled | finishing | finishedStep | finished
  deriving DecidableEq, BEq
open Row

def header := [accepted, budget, compatibility, origin]
def step := [started, answer42, succeeded]
def finish := [finishing, finishedStep, finished]
def driven := header ++ step
def effects := driven ++ [cancelled]
def success := driven ++ finish

structure Input where
  direct : Bool
  strict : Bool
  capacity : Nat
  cut : Nat

structure State where
  turn : Nat := 0
  active : Nat := 0
  queued : Nat := 0
  records : List Row := []
  stable : Nat := 0
  cold : Bool := false

def held (i : Input) (t : Nat) : Nat :=
  if i.direct && !i.strict && 4 ≤ t && t ≤ 6 then 8 else 0

def refused (i : Input) (s : State) : Bool :=
  s.turn == 5 && held i s.turn + s.records.length - s.stable + 1 > i.capacity

inductive Reply where
  | commandPayloadMismatch | acceptedRun | runAlreadyExists | queueFull | ok
  deriving BEq

def result (i : Input) (s : State) : Reply :=
  match s.turn with
  | 0 => .commandPayloadMismatch
  | 1 | 4 => .acceptedRun
  | 2 => .runAlreadyExists
  | _ => if refused i s then .queueFull else .ok

def advance (i : Input) (s : State) : State :=
  let t := s.turn
  let commit := t == 5 && !refused i s
  let rows := s.records ++ (if t == 1 then header else if t == 3 then step
                            else if commit then [cancelled] else [])
  let sync := i.strict || t == 6 || (t == 1 && !i.direct)
  { s with turn := t+1, records := rows, stable := if sync then rows.length else s.stable
           queued := if t == 4 then 1 else 0
           active := if t == 1 then 1 else if commit then 0 else s.active }

def reopen (s : State) : State :=
  { s with turn := s.turn+1, cold := true, active := 0, queued := 0,
           records := s.records.take s.stable }

def resumable (s : State) : Bool := s.stable == 4 || s.stable == 7

def recover (s : State) : State :=
  { s with turn := s.turn+1, queued := if resumable s then 1 else 0 }

def resume (i : Input) (s : State) : State :=
  let entry := s.records == header
  let rows := s.records ++ (if entry then step else finish)
  { s with turn := s.turn+1, records := rows, queued := 0, active := if entry then 1 else 0
           stable := if i.strict then rows.length else s.stable }

def sealRows (s : State) : State := { s with turn := s.turn+1, stable := s.records.length }

def done (i : Input) (s : State) : Bool :=
  s.cold && s.turn ≥ i.cut+2 && s.stable == s.records.length && [0,8,10].contains s.stable

-- All enabled Service successors, not a priority ordering of cold operations.
def service (i : Input) (s : State) : List State :=
  if !s.cold then
    if s.turn < i.cut then [advance i s] else if s.turn == i.cut then [reopen s] else []
  else
    (if s.turn == i.cut+1 then [recover s] else []) ++
    (if s.queued + s.active == 1 then [resume i s] else []) ++
    (if s.records == success && s.stable < s.records.length then [sealRows s] else [])

def safe (i : Input) (s : State) : Bool :=
  let t := s.turn
  let r := s.records
  let hot := !s.cold
  s.stable ≤ r.length && [[],header,driven,effects,success].contains r &&
  [0,4,7,8,10].contains s.stable &&
  (!hot || held i t + r.length - s.stable ≤ i.capacity) &&
  (!(s.cold && t ≤ i.cut+2) || (s.stable == r.length && s.active == 0)) &&
  (!(i.cut ≥ 2 && t ≥ 2 && (i.strict || !i.direct)) || s.stable ≥ header.length) &&
  (!(hot && t == 5) || (s.active == 1 && s.queued == 1 && r == driven)) &&
  (!(hot && t ≥ 6) || ((s.active == 0) == (r == effects) && s.queued == 0)) &&
  (hot || (s.queued == 1) == (t == i.cut+2 && resumable s)) &&
  (!(s.cold && s.active == 1) || (r == driven && s.queued == 0)) &&
  (!done i s || (s.active == 0 && s.queued == 0 && [[],effects,success].contains r)) &&
  (!(s.cold && t > i.cut+2) || r != effects)

-- Result is per operation. QueueFull refuses Commit, not the preceding Cancel ack.
def edge (i : Input) (s n : State) : Bool :=
  let durable := s.records.take s.stable
  let unchanged := n.records == s.records && n.active == s.active && n.stable == s.stable
  (n.records.take n.stable).take s.stable == durable && n.stable ≥ s.stable &&
  (s.cold || (if s.turn == i.cut then
    n.cold && n.records == durable && n.stable == s.stable && n.active == 0 && n.queued == 0
  else
    let reply := result i s
    (reply == .acceptedRun) == (s.turn == 1 || s.turn == 4) &&
    (reply == .queueFull) == refused i s &&
    match s.turn with
    | 0 => reply == .commandPayloadMismatch && unchanged
    | 2 => reply == .runAlreadyExists && unchanged
    | 1 => n.active == 1 && n.records == header &&
           n.stable == (if i.direct && !i.strict then 0 else header.length)
    | 5 => refused i s == (i.direct && !i.strict && i.capacity == 15) &&
           (if refused i s then unchanged && n.queued == 0 else n.records == effects)
    | _ => true))

-- Fuel exhaustion fails. A certificate therefore covers arbitrarily many
-- steps, including any stutters permitted by [Next]_vars.
def check (i : Input) : Nat → State → Bool
  | 0, _ => false
  | fuel+1, s => safe i s && (done i s || !(service i s).isEmpty) &&
      (service i s).all (fun n => edge i s n && check i fuel n)

def inputs : List Input := [false,true].flatMap fun direct =>
  [false,true].flatMap fun strict =>
    (if direct && !strict then [15,16] else [16]).flatMap fun capacity =>
      [1,2,3,4,5,6,7].map fun cut => ⟨direct,strict,capacity,cut⟩

theorem initial : inputs.all (fun i => check i 13 {}) = true := by decide +kernel

inductive Reach (i : Input) : State → Prop where
  | init : Reach i {}
  | next {s n} : Reach i s → n ∈ service i s → Reach i n
  | stutter {s} : Reach i s → Reach i s

theorem invariant {i : Input} (hi : i ∈ inputs) {s : State} (h : Reach i s) :
    safe i s = true ∧ ∀ n ∈ service i s, edge i s n = true := by
  have cert : ∃ k, check i k s = true := by
    induction h with
    | init => exact ⟨13, List.all_eq_true.mp initial i hi⟩
    | stutter _ ih => exact ih
    | next _ hn ih =>
      obtain ⟨k,hk⟩ := ih
      cases k with
      | zero => contradiction
      | succ k =>
        simp only [check, Bool.and_eq_true, List.all_eq_true] at hk
        exact ⟨k, (hk.2 _ hn).2⟩
  obtain ⟨k,hk⟩ := cert
  cases k with
  | zero => contradiction
  | succ k =>
    simp only [check, Bool.and_eq_true, List.all_eq_true] at hk
    exact ⟨hk.1.1, fun n hn => (hk.2 n hn).1⟩
end IpcDurability

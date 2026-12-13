---- CONTRACTS-AS-DATA MODEL ----

EXTENDS Integers, Sequences, FiniteSets

CONSTANT MAX_FILES

VARIABLES state



ContractKind <- {"cli_envelope", "ui_tokens", "accepted_artifacts",
                  "evidence_bundle", "diagnostics", "gate_output"}


SemverComponent <- 0..MAX_FILE_VERSION

Semver == [major: SemverComponent, minor: SemverComponent, patch: SemverComponent]


ContractFile == {
    kind: ContractKind,
    version: Semver,
    path: STRING,
    validated: BOOLEAN
}


DiscoveryReport == {
    total: Nat,
    valid: Nat,
    invalid: Nat,
    errors_by_kind: [ContractKind -> Nat],
    version_violations: SUBSET STRING
}


ContractState == {
    files: SUBSET ContractFile,
    last_report: DiscoveryReport,
    last_validated: STRING,
    gate_passed: BOOLEAN
}



ParseSemver(s) ==
    IF Len(s) = 0 THEN UNDEF
    ELSE
        LET parts == Split(s, ".") IN
        IF Len(parts) /= 3 THEN UNDEF
        ELSE
            LET m == IF IsDigitString(parts[1]) THEN Int(parts[1]) ELSE UNDEF IN
            LET n == IF IsDigitString(parts[2]) THEN Int(parts[2]) ELSE UNDEF IN
            LET p == IF IsDigitString(parts[3]) THEN Int(parts[3]) ELSE UNDEF IN
            IF m = UNDEF \/ n = UNDEF \/ p = UNDEF THEN UNDEF
            ELSE IF m > MAX_FILE_VERSION \/ n > MAX_FILE_VERSION \/ p > MAX_FILE_VERSION THEN UNDEF
            ELSE IF (Len(parts[1]) > 1 AND Head(parts[1]) = "0") \/
                   (Len(parts[2]) > 1 AND Head(parts[2]) = "0") \/
                   (Len(parts[3]) > 1 AND Head(parts[3]) = "0") THEN UNDEF
            ELSE [major |-> m, minor |-> n, patch |-> p]
            END
        END
    END


CompareSemver(v1, v2) ==
    IF v1 = UNDEF \/ v2 = UNDEF THEN 0
    ELSE
        IF v2[major] > v1[major] THEN 1
        ELSIF v2[major] < v1[major] THEN -1
        ELSIF v2[minor] > v1[minor] THEN 1
        ELSIF v2[minor] < v1[minor] THEN -1
        ELSIF v2[patch] > v1[patch] THEN 1
        ELSIF v2[patch] < v1[patch] THEN -1
        ELSE 0
        END
    END


IsValidContractFile(f) ==
    f \in ContractFile
    /\ f\kind \in ContractKind
    /\ ParseSemver(f\version) \in Semver
    /\ f\validated = TRUE


DiscoverContracts(files: SUBSET ContractFile) ==
    LET valid_files == {f \in files : IsValidContractFile(f)} IN
    LET invalid_files == files \ valid_files IN
    LET errors_by_kind == [k \in ContractKind |-> Card({f \in invalid_files : f\kind = k})] IN
    LET version_violations == {f\path : f \in invalid_files /\ NOT IsValidContractFile(f)} IN
    [total |-> Card(files),
     valid |-> Card(valid_files),
     invalid |-> Card(invalid_files),
     errors_by_kind |-> errors_by_kind,
     version_violations |-> version_violations]


EnforceVersionConstraint(old_ver: Semver, new_ver: Semver) ==
    CompareSemver(old_ver, new_ver) >= 0


MonotonicVersion(old_ver: Semver, new_ver: Semver) ==
    IF old_ver = UNDEF \/ new_ver = UNDEF THEN TRUE
    ELSE CompareSemver(old_ver, new_ver) >= 0



Invariant001 ==
    state\gate_passed => state\last_report\valid = state\last_report\total
    /\ state\last_report\invalid = 0


Invariant002 ==
    state\last_report\total = state\last_report\valid + state\last_report\invalid


Invariant003 ==
    state\last_report\invalid = [k \in ContractKind |-> state\last_report\errors_by_kind[k]] \ENFORCE \Sum


Invariant004 ==
    state\gate_passed => Len(state\last_report\version_violations) = 0


Invariant005 ==
    TRUE


Invariant006 ==
    {f \in state\files : IsValidContractFile(f)} \subseteq
        {f : f\version /= "" /\ ParseSemver(f\version) /= UNDEF}


Invariant007 ==
    Len(state\last_validated) > 0
    /\ Substring(state\last_validated, 1, 4) \in 2000..2099



Invariant008 ==
    {f \in state\files : NOT IsValidContractFile(f)} \subseteq
        {f\path : f \in state\files /\ f\path \in state\last_report\version_violations}



PropertyOBL009 ==
    A contract file can only be updated if its new version >= old version.
    \A old_f, new_f \in ContractFile :
        old_f\path = new_f\path /\ IsValidContractFile(old_f) /\ IsValidContractFile(new_f) =>
            MonotonicVersion(old_f\version, new_f\version)


PropertyOBL010 ==
    Any contract file not satisfying CUE schema is marked invalid.
    \A f \in ContractFile :
        NOT IsValidContractFile(f) =>
            f \in {f' \in state\files : IsValidContractFile(f') = FALSE}


PropertyOBL011 ==
    The system never accepts a version downgrade.
    \A old_state, new_state \in ContractState :
        Next(old_state, new_state) =>
            \A f \in old_state\files :
                \E f' \in new_state\files :
                    f\path = f'\path =>
                        MonotonicVersion(f\version, f'\version)



LivenessValidated ==
    []<>(state\files \subseteq {f : IsValidContractFile(f)})


LivenessGatePass ==
    []<>(state\gate_passed <=>
        state\last_report\valid = state\last_report\total
        /\ state\last_report\invalid = 0
        /\ Len(state\last_report\version_violations) = 0)



Init ==
    state = [files |-> {},
             last_report |-> [total |-> 0, valid |-> 0, invalid |-> 0,
                               errors_by_kind |-> [k \in ContractKind |-> 0],
                               version_violations |-> {}],
             last_validated |-> "1970-01-01T00:00:00Z",
             gate_passed |-> TRUE]


AddFile(f: ContractFile) ==
    /\ f\kind \in ContractKind
    /\ Len(f\path) > 0
    /\ Card(state\files) < MAX_FILES
    /\ state' = [state EXCEPT
                  \files = state\files \union {f},
                  last_report |-> DiscoverContracts(state\files \union {f}),
                  last_validated |-> CURRENT_TIME]


RemoveFile(path: STRING) ==
    /\ path \in {f\path : f \in state\files}
    /\ state' = [state EXCEPT
                  \files = {f \in state\files : f\path /= path},
                  last_report |-> DiscoverContracts(state\files \ {f : f\path = path}),
                  last_validated |-> CURRENT_TIME]


UpdateVersion(path: STRING, new_ver: Semver) ==
    /\ \E f \in state\files : f\path = path
    /\ \E old_f \in state\files : old_f\path = path /\ MonotonicVersion(old_f\version, new_ver)
    /\ state' = [state EXCEPT
                  \files = {f \in state\files : f\path /= path} \union
                           {[f EXCEPT \version = new_ver] : f \in state\files /\ f\path = path},
                  last_report |-> DiscoverContracts(state\files \ {f : f\path = path} \union
                                                    {[f EXCEPT \version = new_ver] : f \in state\files /\ f\path = path}),
                  last_validated |-> CURRENT_TIME]


RunDiscovery ==
    /\ state' = [state EXCEPT
                  last_report |-> DiscoverContracts(state\files),
                  gate_passed |-> (state\last_report\valid = state\last_report\total
                                   /\ state\last_report\invalid = 0
                                   /\ Len(state\last_report\version_violations) = 0),
                  last_validated |-> CURRENT_TIME]


Next == AddFile(_) \/ RemoveFile(_) \/ UpdateVersion(_, _) \/ RunDiscovery


Spec == Init /\ [][][Next]_state



Inv001 == Invariant001
Inv002 == Invariant002
Inv003 == Invariant003
Inv004 == Invariant004
Inv005 == Invariant005
Inv006 == Invariant006
Inv007 == Invariant007
Inv008 == Invariant008


PropOBL009 == PropertyOBL009
PropOBL010 == PropertyOBL010
PropOBL011 == PropertyOBL011


Liveness1 == LivenessValidated
Liveness2 == LivenessGatePass


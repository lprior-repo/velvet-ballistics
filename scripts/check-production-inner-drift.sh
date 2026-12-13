#!/usr/bin/env bash

set -euo pipefail

if ! command -v perl >/dev/null 2>&1; then
  printf 'Missing required tool: perl\n' >&2
  exit 2
fi

REPO_ROOT=$(git rev-parse --show-toplevel)
cd "$REPO_ROOT"

MIRROR_DIR="verification/verus/production_inner"
LOG_DIR="target/verus-drift"
mkdir -p "$LOG_DIR"
LOG="$LOG_DIR/drift.log"
: > "$LOG"

if [ ! -d "$MIRROR_DIR" ]; then
  printf 'Mirror directory missing: %s\n' "$MIRROR_DIR" >&2
  exit 2
fi

drift_count=0
mirror_count=0

extract_claims() {
  local mirror="$1"

  awk '
    BEGIN { drift_pending = 0; master_emitted = 0 }
    {
      if (drift_pending && /^[[:space:]]*\/\//) {
        line = $0
        if (match(line, /`[A-Za-z0-9_.\/-]+:[0-9]+-[0-9]+`/)) {
          path = substr(line, RSTART + 1, RLENGTH - 2)
          if (!master_emitted) {
            print "master " NR " " path
            master_emitted = 1
          } else {
            print "claim " NR " " path
          }
          drift_pending = 0
          next
        }
      }
      if (/^[[:space:]]*\/\/[[:space:]]*DRIFT POLICY:/) {
        line = $0
        if (match(line, /`[A-Za-z0-9_.\/-]+:[0-9]+-[0-9]+`/)) {
          path = substr(line, RSTART + 1, RLENGTH - 2)
          if (!master_emitted) {
            print "master " NR " " path
            master_emitted = 1
          } else {
            print "claim " NR " " path
          }
          next
        }
        drift_pending = 1
        next
      }
    }
  ' "$mirror"

  perl -ne '
    if (/^\s*\/\/\s*REMOVED:\s*(?:.*\s)?\x60([A-Za-z0-9_.\/-]+:[0-9]+-[0-9]+)\x60/) {
      print "skip " . $. . " $1\n";
      next;
    }
    if (/^\s*\/\/\s*Production(?:\s+source)?\s+\x60([A-Za-z0-9_.\/-]+:[0-9]+-[0-9]+)\x60/) {
      print "claim " . $. . " $1\n";
      next;
    }
    if (/^\s*\/\/\s*Production\s+source:\s*\x60([A-Za-z0-9_.\/-]+:[0-9]+-[0-9]+)\x60/) {
      print "claim " . $. . " $1\n";
      next;
    }
    if (/^\s*\/\/\s*SUBSTITUTED:.*\x60([A-Za-z0-9_.\/-]+:[0-9]+-[0-9]+)\x60/) {
      print "claim " . $. . " $1\n";
      next;
    }
    if (/^\s*\/\/\s*VERBATIM PRODUCTION:\s+([A-Za-z0-9_.\/-]+:[0-9]+-[0-9]+)\s*$/) {
      print "claim " . $. . " $1\n";
      next;
    }
    if (/^\s*\/\/\s*VERBATIM PRODUCTION:\s*(.*)$/) {
      $verbat_pending = 1;
      next;
    }
    if ($verbat_pending && /^\s*\/\/\s*Source:\s*([A-Za-z0-9_.\/-]+:[0-9]+-[0-9]+)\s*$/) {
      print "claim " . $. . " $1\n";
      $verbat_pending = 0;
      next;
    }
    if (/^[^\/]/) {
      $verbat_pending = 0;
    }
    if (/^\s*\/\/\s*Source:\s*([A-Za-z0-9_.\/-]+:[0-9]+-[0-9]+)\s*$/) {
      print "claim " . $. . " $1\n";
      next;
    }
    if (/^\s*\/\/\s*\d+\..*\x60([A-Za-z0-9_.\/-]+:[0-9]+-[0-9]+)\x60\s*[.`]?\s*$/) {
      print "claim " . $. . " $1\n";
      next;
    }
  ' "$mirror"
}

resolve_range() {
  local range="$1" master_dir="$2"
  local rel_path="${range%:*}"
  local line_range="${range##*:}"
  local start end

  if [ "$rel_path" = "$range" ]; then
    line_range=""
  fi

  if [ -z "$line_range" ]; then
    start=1
    end=0
  else
    start="${line_range%-*}"
    end="${line_range#*-}"
  fi

  case "$rel_path" in
    */*) ;;
    *)
      if [ "$master_dir" != "." ] && [ -n "$master_dir" ]; then
        rel_path="${master_dir}/${rel_path}"
      fi
      ;;
  esac

  local abs_path="$REPO_ROOT/$rel_path"

  if [ ! -f "$abs_path" ]; then
    printf 'absent %s %s %s\n' "$abs_path" "$start" "$end"
    return
  fi

  local file_lines
  file_lines=$(wc -l < "$abs_path")
  if [ -z "$line_range" ]; then
    end="$file_lines"
  fi
  if [ "$end" -gt "$file_lines" ] || [ "$start" -lt 1 ]; then
    printf 'out_of_bounds %s %s %s\n' "$abs_path" "$start" "$end"
    return
  fi

  printf 'ok %s %s %s\n' "$abs_path" "$start" "$end"
}

derive_master_dir() {
  local master_path="$1"
  case "$master_path" in
    */*) printf '%s\n' "${master_path%/*}" ;;
    *) printf '.\n' ;;
  esac
}

strip_noise() {
  perl -0777 -pe '
    s{/\*.*?\*/}{}gs;
    s{^\h*//.*$}{}gm;
    s{^\h*#\[\h*(?:error|derive)\h*\((?:[^()]|\((?:[^()]|\([^()]*\))*\))*\)]\n}{}gm;
    s{^\s*#!?\[[^\]]*\]\s*$}{}gm;
    s{\(\s*#\[\s*from\s*\]\s*}{(}g;
    s{\bpub\s*\(\s*crate\s*\)\b}{pub}g;
    s{//.*$}{};
  '
}

extract_identifiers() {
  strip_noise \
    | perl -ne '
        s{\blet\s+(?:mut\s+)?[A-Za-z_][A-Za-z0-9_]*\s*=}{let =}g;
        s{[A-Za-z_][A-Za-z0-9_]*::}{}g;
        while (/[A-Za-z_][A-Za-z0-9_]*/g) {
          my $id = $&;
          next if substr($_, pos($_), 1) eq "(";
          next if length($id) < 3;
          next if $id =~ /^(?:pub|fn|impl|struct|enum|match|use|mod|self|Self|return|let|const|static|where|for|in|if|else|while|loop|break|continue|true|false|None|Some|Ok|Err|u8|u16|u32|u64|u128|usize|i8|i16|i32|i64|i128|isize|bool|str|String|Vec|Box|Option|Result|HashSet|HashMap|BTreeSet|BTreeMap|PhantomData|Default|copy|clone|debug)$/;
          next if $id =~ /^[a-z]+$/;
          next if $id =~ /^[A-Z_]+$/ && length($id) < 7;
          print "$id\n";
        }
      ' \
    | sort -u
}

filter_noise_words() {
  grep -vE '^(crate|derive|non_exhaustive|must_use|repr|error|from|allow|forbid|deny|warn|impl|fn|pub|struct|enum|use|mod|where|let|mut|const|static|match|return|self|Self|true|false|None|Some|Ok|Err|line|lines|verbatim|byte|preserved|removed|declared|production|mirror|stub|local|header|note|comment|doc|string|section|substitution|variant|discriminant|block|name|fn_name|impl_block|error_msg|the|and|for|with|from|that|this|of|in|to|or|is|as|by|on|at|are|be|it|an|a|see|via|per|all|any|each|their|these|those|which|both|never|always|still|also|even|after|before|same|other|must|should|cannot|will|would|could|may|might|do|does|did|done|when|where|why|how|what|whom|whose|been|being|have|has|had|not|but|yet|so|because|since|although|though|unless|until|while|whereas|wherever|here|above|below|under|over|between|through|against|among|into|onto|upon|within|without|out|off|down|up|again|further|then|once|such|very|too|only|own|than|now|just|about|drift|substituted|removed|policy|sources|coverage|bindings|binding|debt|ledgers|sections|crates|source|range|body|naming|include|including|excludes|exclude|except|besides|apart|alongside|replacing|replaced|extended|extends|substitution|reason|rationale|description|notes|hint|hints|field|fields|variants|argument|arguments|parameter|parameters|signature|signatures|version|versions|build|rebuild|target|targets|companion|companions|part|parts|piece|pieces|tier|tiers|api|apis|adheres|adhere|expand|expands|expanded|rule|rules|fact|facts|role|roles|effect|effects|sum|sums|summed|step|steps|level|levels|share|shares|shared|gap|gaps|policies|policy|again|details|detail|silent|silently|surface|surfaces|also|value|values|output|outputs|input|inputs|result|results)$' || true
}

extract_struct_fields() {
  strip_noise \
    | perl -0777 -ne '
        while (/\bstruct\s+([A-Za-z_][A-Za-z0-9_]*)/g) {
          my $name = $1;
          my $rest = substr($_, pos($_));
          my $brace = index($rest, "{");
          my $semi = index($rest, ";");
          next if $brace < 0;
          next if $semi >= 0 && $semi < $brace;
          my $depth = 0;
          my $i = $brace;
          my $len = length($rest);
          my ($body_start, $body_end);
          while ($i < $len) {
            my $c = substr($rest, $i, 1);
            if ($c eq "{") { $depth++; $body_start = $i + 1 if $depth == 1 && !defined $body_start; }
            elsif ($c eq "}") { $depth--; if ($depth == 0) { $body_end = $i; last; } }
            $i++;
          }
          $body_end = $len if !defined $body_end && defined $body_start;
          next unless defined $body_end;
          my $body = substr($rest, $body_start, $body_end - $body_start);
          for my $line (split /\n/, $body) {
            if ($line =~ /^\s*(?:pub\s*(?:\([^)]*\))?\s*)?([A-Za-z_][A-Za-z0-9_]*)\s*:/) {
              print "$name $1\n";
            }
          }
          pos($_) = pos($_) + $body_end + 1;
        }
      ' \
    | sort -u
}

source "$REPO_ROOT/scripts/verus-native-bindings.sh"
native_ready=0

for mirror in "$MIRROR_DIR"/*.rs; do
  [ -e "$mirror" ] || continue
  mirror_count=$((mirror_count + 1))
  mirror_rel="${mirror#"$REPO_ROOT/"}"

  claims=$(extract_claims "$mirror")
  if [ -z "$claims" ]; then
    {
      printf '\n=== %s ===\n' "$mirror_rel"
      printf 'DRIFT: no claimed production source range found in header\n'
    } | tee -a "$LOG"
    drift_count=$((drift_count + 1))
    continue
  fi

  native_facade=0
  declare -A native_claims=()
  if [ "$mirror_rel" = "verification/verus/production_inner/try_from_parts_production.rs" ]; then
    native_facade=1
    if [ "$native_ready" -eq 0 ]; then
      if ! verus_native_build "$REPO_ROOT" "$LOG_DIR/native" >> "$LOG" 2>&1; then
        printf 'DRIFT: native production build failed; see %s\n' "$LOG" >&2
        drift_count=$((drift_count + 1))
        continue
      fi
      native_ready=1
    fi
    if ! verus_native_check_facade "$REPO_ROOT" "$REPO_ROOT/$mirror" >> "$LOG" 2>&1; then
      printf 'DRIFT: native constructor identity failed; see %s\n' "$LOG" >&2
      drift_count=$((drift_count + 1))
      continue
    fi
  fi

  master_path=$(printf '%s\n' "$claims" | awk '$1 == "master" { $1=""; $2=""; sub(/^  */,""); print; exit }')
  master_dir=$(derive_master_dir "$master_path")
  if [ -z "$master_dir" ]; then
    master_dir="."
  fi

  mirror_ids=$(extract_identifiers < "$mirror" | filter_noise_words)

  mirror_struct_fields=$(extract_struct_fields < "$mirror")

  claim_drift=0
  while IFS= read -r claim_line; do
    [ -z "$claim_line" ] && continue
    klass=$(printf '%s' "$claim_line" | awk '{print $1}')
    range=$(printf '%s' "$claim_line" | awk '{$1=""; $2=""; sub(/^  */,""); print}' | sed 's/[[:space:]]*$//')

    if [ "$klass" = "master" ]; then
      continue
    fi

    if [ "$klass" = "skip" ]; then
      continue
    fi

    resolution=$(resolve_range "$range" "$master_dir")
    status=$(printf '%s' "$resolution" | awk '{print $1}')
    abs_path=$(printf '%s' "$resolution" | awk '{print $2}')
    start=$(printf '%s' "$resolution" | awk '{print $3}')
    end=$(printf '%s' "$resolution" | awk '{print $4}')

    case "$status" in
      absent)
        {
          printf '\n=== %s ===\n' "$mirror_rel"
          printf 'DRIFT: claimed production source missing: %s\n' \
            "${abs_path#"$REPO_ROOT/"}"
        } | tee -a "$LOG"
        claim_drift=1
        continue
        ;;
      out_of_bounds)
        {
          printf '\n=== %s ===\n' "$mirror_rel"
          printf 'DRIFT: claimed range out of bounds: %s\n' "$range"
        } | tee -a "$LOG"
        claim_drift=1
        continue
        ;;
    esac

    if [ "$native_facade" -eq 1 ]; then
      if [ "$abs_path" != "$REPO_ROOT/crates/vb_core/src/workflow/compiled.rs" ] \
        && [ "$abs_path" != "$REPO_ROOT/crates/vb_core/src/workflow/parts.rs" ] \
        && [ "$abs_path" != "$REPO_ROOT/crates/vb_core/src/workflow/error.rs" ]; then
        printf 'DRIFT: unexpected native source claim %s\n' "$range" | tee -a "$LOG"
        claim_drift=1
        continue
      fi
      if ! native_name=$(verus_native_claim "$abs_path" "$start" "$end" 2>> "$LOG"); then
        printf 'DRIFT: incomplete/stale native definition claim %s\n' "$range" | tee -a "$LOG"
        claim_drift=1
        continue
      fi
      if [ -n "${native_claims[$native_name]:-}" ]; then
        printf 'DRIFT: duplicate native definition claim %s\n' "$native_name" | tee -a "$LOG"
        claim_drift=1
      fi
      native_claims[$native_name]=1
      printf 'NATIVE_DEFINITION_BOUND %s %s\n' "$native_name" "$range" >> "$LOG"
      continue
    fi

    prod_ids=$(sed -n "${start},${end}p" "$abs_path" \
      | extract_identifiers \
      | filter_noise_words)

    missing=$(comm -23 \
      <(printf '%s\n' "$prod_ids") \
      <(printf '%s\n' "$mirror_ids") \
      || true)

    if [ -n "$missing" ]; then
      {
        printf '\n=== %s ===\n' "$mirror_rel"
        printf 'DRIFT: production identifiers in %s missing from mirror:\n' \
          "${abs_path#"$REPO_ROOT/"}"
        printf '%s\n' "$missing" | sed 's/^/  - /'
      } | tee -a "$LOG"
      claim_drift=1
    fi

    prod_struct_fields=$(sed -n "${start},${end}p" "$abs_path" \
      | extract_struct_fields)
    scoped_prod_fields=$(awk 'NR==FNR { names[$1]=1; next } ($1 in names)' \
      <(printf '%s\n' "$mirror_struct_fields") \
      <(printf '%s\n' "$prod_struct_fields") \
      | sort -u || true)
    missing_fields=$(comm -23 \
      <(printf '%s\n' "$scoped_prod_fields") \
      <(printf '%s\n' "$mirror_struct_fields") \
      || true)

    if [ -n "$missing_fields" ]; then
      {
        printf '\n=== %s ===\n' "$mirror_rel"
        printf 'DRIFT: production struct fields in %s missing from the same-named mirror struct:\n' \
          "${abs_path#"$REPO_ROOT/"}"
        printf '%s\n' "$missing_fields" | sed 's/^/  - /'
      } | tee -a "$LOG"
      claim_drift=1
    fi
  done <<< "$claims"

  if [ "$native_facade" -eq 1 ]; then
    for native_name in try_from_parts WorkflowParts WorkflowError; do
      if [ -z "${native_claims[$native_name]:-}" ]; then
        printf 'DRIFT: missing native definition claim %s\n' "$native_name" | tee -a "$LOG"
        claim_drift=1
      fi
    done
  fi
  drift_count=$((drift_count + claim_drift))
done

EXTERN_DIR="verification/verus"
extern_scan_count=0
extern_drift_count=0

extract_id_extern() {
  strip_noise \
    | perl -ne '
        while (/[A-Za-z_][A-Za-z0-9_]*/g) {
          my $id = $&;
          next if length($id) < 2;
          next if $id =~ /^(?:pub|fn|impl|struct|enum|match|use|mod|self|Self|return|let|const|static|where|for|in|if|else|while|loop|break|continue|true|false|None|Some|Ok|Err|u8|u16|u32|u64|u128|usize|i8|i16|i32|i64|i128|isize|bool|str|String|Vec|Box|Option|Result|HashSet|HashMap|BTreeSet|BTreeMap|PhantomData|Default|copy|clone|debug)$/;
          print "$id\n";
        }
      ' \
    | sort -u
}

candidate_tokens() {
  local name="$1"
  printf '%s\n' "$name"
  case "$name" in
    Mirror*) printf '%s\n' "${name#Mirror}" ;;
  esac
  case "$name" in
    Spec*) printf '%s\n' "${name#Spec}" ;;
  esac
  case "$name" in
    *_pure) printf '%s\n' "${name%_pure}" ;;
  esac
  case "$name" in
    *_decision) printf '%s\n' "${name%_decision}" ;;
  esac
  case "$name" in
    production_*) printf '%s\n' "${name#production_}" ;;
  esac
  case "$name" in
    spec_*) printf '%s\n' "${name#spec_}" ;;
  esac
}

parse_extern_ledger() {
  local extern_file="$1"
  perl -ne '
    my $max_gap = 5;
    if (/^\h*\/\/\h*\-\h+(?:[A-Za-z_][A-Za-z0-9_]*\h+)?\x60([A-Za-z_][A-Za-z0-9_]*(?:::[A-Za-z_][A-Za-z0-9_]*)*)/) {
      $pending_id = $1;
      $pending_line = $.;
    }
    if (/\s*\<-\s+([A-Za-z0-9_.\/-]+)(?::(\d+)(?:-(\d+))?)?/) {
      my $path = $1;
      my $start = defined $2 ? $2 : 1;
      my $end = defined $3 ? $3 : (defined $2 ? $2 : 0);
      my $gap = defined $pending_line ? ($. - $pending_line) : 999;
      if ($path =~ m{^crates/} && defined $pending_id && $gap <= $max_gap) {
        printf("%s %d %s %d %d\n", $pending_id, $., $path, $start, $end);
      }
      $pending_id = undef;
      $pending_line = undef;
    }
  ' "$extern_file"
}

check_extern_entry() {
  local named_id="$1"
  local abs_path="$2"
  local start="$3"
  local end="$4"
  local extern_rel="$5"
  local line_no="$6"

  if [ ! -f "$abs_path" ]; then
    {
      printf '\n=== %s (BINDING LEDGER @ line %s) ===\n' "$extern_rel" "$line_no"
      printf 'DRIFT: claimed production source missing: %s\n' \
        "${abs_path#"$REPO_ROOT/"}"
    } | tee -a "$LOG"
    return 1
  fi

  local file_lines
  file_lines=$(wc -l < "$abs_path")

  if [ "$end" -eq 0 ]; then
    end="$file_lines"
  fi
  if [ "$start" -lt 1 ]; then start=1; fi
  if [ "$end" -gt "$file_lines" ]; then end="$file_lines"; fi
  if [ "$start" -gt "$end" ]; then
    {
      printf '\n=== %s (BINDING LEDGER @ line %s) ===\n' "$extern_rel" "$line_no"
      printf 'DRIFT: claimed range is empty after clamping: %s:%s-%s (file has %s lines)\n' \
        "${abs_path#"$REPO_ROOT/"}" "$start" "$end" "$file_lines"
    } | tee -a "$LOG"
    return 1
  fi

  local ctx_start ctx_end
  ctx_start=$(( start > 5 ? start - 5 : 1 ))
  ctx_end=$(( end + 5 < file_lines ? end + 5 : file_lines ))

  local prod_ids
  prod_ids=$(sed -n "${ctx_start},${ctx_end}p" "$abs_path" | extract_id_extern)

  local key_token
  key_token=$(printf '%s' "$named_id" | awk -F'::' '{print $NF}')

  local found=0
  local candidate
  while IFS= read -r candidate; do
    [ -z "$candidate" ] && continue
    if printf '%s\n' "$prod_ids" | grep -qxF "$candidate"; then
      found=1
      break
    fi
  done < <(candidate_tokens "$key_token")

  if [ "$found" -eq 1 ]; then
    return 0
  fi

  {
    printf '\n=== %s (BINDING LEDGER @ line %s) ===\n' "$extern_rel" "$line_no"
    printf 'DRIFT: production identifier `%s` (last segment `%s`) not found in %s:%s-%s (window %s-%s)\n' \
      "$named_id" "$key_token" "${abs_path#"$REPO_ROOT/"}" \
      "$start" "$end" "$ctx_start" "$ctx_end"
  } | tee -a "$LOG"
  return 1
}

for extern_file in "$EXTERN_DIR"/extern_*.rs; do
  [ -e "$extern_file" ] || continue
  extern_scan_count=$((extern_scan_count + 1))
  extern_rel="${extern_file#"$REPO_ROOT/"}"

  entries=$(parse_extern_ledger "$extern_file")
  [ -z "$entries" ] && continue

  extern_drift=0
  while IFS= read -r entry; do
    [ -z "$entry" ] && continue
    named_id=$(printf '%s' "$entry" | awk '{print $1}')
    line_no=$(printf '%s' "$entry" | awk '{print $2}')
    rel_path=$(printf '%s' "$entry" | awk '{print $3}')
    start=$(printf '%s' "$entry" | awk '{print $4}')
    end=$(printf '%s' "$entry" | awk '{print $5}')

    abs_path="$REPO_ROOT/$rel_path"
    if ! check_extern_entry "$named_id" "$abs_path" "$start" "$end" "$extern_rel" "$line_no"; then
      extern_drift=1
    fi
  done <<< "$entries"

  extern_drift_count=$((extern_drift_count + extern_drift))
done

total_drift=$((drift_count + extern_drift_count))
{
  printf '\n=== Summary ===\n'
  printf 'Mirror files checked:  %d\n' "$mirror_count"
  printf 'Extern files scanned:  %d\n' "$extern_scan_count"
  printf 'Drift findings:        %d\n' "$total_drift"
  printf 'Log:                   %s\n' "$LOG"
} | tee -a "$LOG"

if [ "$total_drift" -gt 0 ]; then
  printf '\nPRODUCTION-INNER DRIFT DETECTED. See %s\n' "$LOG" >&2
  exit 1
fi
printf '\nProduction-inner drift gate: PASS\n'
exit 0

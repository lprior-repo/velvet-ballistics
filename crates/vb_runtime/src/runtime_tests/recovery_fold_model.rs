// Each TLC edge extends its parent's concrete fold, not an independently
// reconstructed summary. P spans a nonempty segment ending at a live pause.
const FOLD_PATHS: &str = include_str!("../../tests/fixtures/checkpoint/fold.rows");

#[derive(Clone)]
struct FoldPath<'a> {
    fold: RecoveryFold<'a>,
    read: usize,
    accepted: usize,
}

impl<'a> FoldPath<'a> {
    fn consume_to(&mut self, source: &Story, end: usize) {
        assert!(end > self.read);
        for row in &source.rows[self.read..end] {
            self.fold.push(row);
        }
        self.read = end;
        if self
            .fold
            .checkpoint_pause(true)
            .is_ok_and(|image| image.is_some())
        {
            self.accepted += 1;
        }
    }

    fn extend(&mut self, source: &'a Story, action: &str, pauses: &[usize]) -> Check {
        match action {
            "P" => {
                let next = pauses
                    .iter()
                    .find(|&&n| n > self.read)
                    .ok_or("no next pause")?;
                self.consume_to(source, *next);
            }
            "F" => self.consume_to(source, source.rows.len()),
            "R" => {
                let image = self
                    .fold
                    .checkpoint_pause(true)?
                    .ok_or("restore without pause")?;
                self.fold =
                    RecoveryFold::from_image(&source.known, RunImage::load(&image.store()?)?)?;
            }
            "D" => self
                .fold
                .push(source.rows[..self.read].last().ok_or("no previous row")?),
            _ => return Err(format!("unknown fold action {action}").into()),
        }
        Ok(())
    }

    fn check(&self, source: &Story, result: &str, path: &str) -> Check {
        let eligible = self.fold.checkpoint_pause(true);
        let deferred = self.fold.checkpoint_pause(false);
        match result {
            "Refused" => {
                let error = eligible.err().ok_or("duplicate row did not poison fold")?;
                check_condition!(
                    error
                        .to_string()
                        .contains("incomplete bound event sequence"),
                    "{path}: {error}"
                );
                check_assert_eq!(deferred, Err(error), "{path}");
                check_condition!(self.fold.image().is_none());
            }
            "Over" => {
                check_assert_eq!(eligible?, None, "{path}");
                check_assert_eq!(deferred?, None, "{path}");
                check_assert_eq!(
                    source.says(&self.fold),
                    Err("durable recovery failed: only all rows can tell: the run is over".into())
                );
            }
            "Image" => self.check_image(source, eligible?.ok_or("missing live image")?, path)?,
            _ => return Err(format!("unknown fold result {result}").into()),
        }
        Ok(())
    }

    fn check_image(&self, source: &Story, image: RunImage, path: &str) -> Check {
        check_assert_eq!(self.fold.checkpoint_pause(false)?, None, "{path}");
        let prefix = &source.rows[..self.read];
        let full = source.replay_all_rows(prefix);
        check_condition!(
            matches!(full, Ok(Ok(_))),
            "{path}: expected resumable prefix"
        );
        same(&source.says(&self.fold), &full, path);
        let runtime = &source.world.runtime;
        let expected = source.at(|| runtime.image_of_rows(RUN, prefix))?;
        check_assert_eq!(Some(&image), expected.as_ref(), "{path}");
        check_assert_eq!(
            image.covers().last,
            prefix.last().ok_or("missing last row")?.seq()
        );
        check_assert_eq!(image.covers().rows_digest, RunImage::rows_digest(prefix)?);
        Ok(())
    }
}

fn replay_fold_paths(source: &Story) -> Check {
    let first = *source.pauses.first().ok_or("no first pause")?;
    let last = *source.pauses.last().ok_or("no last pause")?;
    check_condition!(first < last && last < source.rows.len());
    let initial = FoldPath {
        fold: RecoveryFold::new(&source.known),
        read: 0,
        accepted: 0,
    };
    let mut paths = std::collections::BTreeMap::from([("", initial)]);
    for row in FOLD_PATHS.lines() {
        let fields: Vec<_> = row.split('|').collect();
        let [path, accepted, result] = fields.as_slice() else {
            return Err(row.into());
        };
        let (parent, action) = path.split_at(path.len().checked_sub(1).ok_or("empty path")?);
        let mut next = paths.get(parent).ok_or("missing parent path")?.clone();
        next.extend(source, action, &[first, last])?;
        check_assert_eq!(next.accepted, accepted.parse::<usize>()?, "{row}");
        next.check(source, result, path)?;
        check_condition!(paths.insert(*path, next).is_none(), "duplicate {path}");
    }
    check_assert_eq!(paths.len(), 29);
    Ok(())
}

#[test]
fn recovery_fold_replays_tlc_paths() -> Check {
    install_deterministic_time_source_for_test(DeterministicTimeSource::new(1_000));
    for name in ["retry_later", "collect", "gates_in_loop"] {
        replay_fold_paths(&story(find(name)?)?).map_err(|error| format!("{name}: {error}"))?;
    }
    Ok(())
}

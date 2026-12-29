use super::*;
use crate::recovery::readers::RowReader;
use crate::runtime::{run_image::RowsDigest, tlc_paths};

#[derive(Default)]
struct Probe {
    head: HeadRows,
    digest: RowsDigest,
    count: usize,
    stored: Option<(RunImage, Vec<u8>)>,
}

impl Probe {
    fn push(&mut self, source: &Story) -> Check<String> {
        let row = source.rows.get(self.count).ok_or("missing model row")?;
        self.head.push(row);
        self.digest.push(row)?;
        self.count += 1;
        assert_eq!(
            self.head.read.workflow()?,
            source.known.recovered.workflow.digest()
        );
        assert_eq!(self.head.read.last(), Some(row.seq()));
        self.check_binding(&source.rows[..self.count])?;
        let admission = self.head.admissions.admission();
        let origin = match &admission {
            None => false,
            Some(value) => match self.head.origin.recover(RUN, value) {
                Ok(Some(millis)) => source.rows[..self.count].iter().any(|event| {
                    matches!(event, J::RunBudgetOriginEvent { started_millis, .. } if *started_millis == millis)
                }),
                Err(RuntimeError::RecoveryCannotResume { reason }) if reason == "budget_origin_missing" => false,
                other => return Err(format!("unexpected origin {other:?}").into()),
            },
        };
        let flag = |b| if b { "TRUE" } else { "FALSE" };
        Ok(format!(
            "{}:{}:{}",
            self.count,
            flag(admission.is_some()),
            flag(origin)
        ))
    }

    fn check_binding(&self, rows: &[J]) -> Check {
        let digest = RunImage::rows_digest(rows)?;
        assert_eq!(postcard::to_allocvec(&self.digest)?, digest);
        assert_ne!(digest, [0; 32]);
        // Each prior row must still matter after the latest append.
        for position in 0..rows.len() {
            let mut shorter = rows.to_vec();
            shorter.remove(position);
            assert_ne!(RunImage::rows_digest(&shorter)?, digest);
        }
        Ok(())
    }

    fn store(&mut self, source: &Story) -> Check<String> {
        let rows = &source.rows[..self.count];
        let image = source
            .at(|| source.world.runtime.image_of_rows(RUN, rows))?
            .ok_or("missing image at successful step")?;
        let cover = image.covers();
        assert_eq!(cover.run, RUN);
        assert_eq!(Some(cover.last), self.head.read.last());
        assert_eq!(cover.rows_digest, RunImage::rows_digest(rows)?);
        assert_eq!(image.head, self.head);
        assert_eq!(image.digest, self.digest);
        let bytes = image.store()?;
        self.stored = Some((image, bytes));
        Ok(self.count.to_string())
    }

    fn load(&mut self, op: &str) -> Check<String> {
        let (original, mut bytes) = self.stored.take().ok_or("load before store")?;
        match op {
            "Whole" => (),
            "Torn" => {
                bytes.pop().ok_or("empty envelope")?;
            }
            "Flip" => *bytes.last_mut().ok_or("empty envelope")? ^= 1,
            "Trailing" => {
                let mut body = image::open(&bytes)?.to_vec();
                body.push(0);
                bytes = image::seal(&body)?;
            }
            "Empty" => bytes = image::seal(&[])?,
            _ => return Err("unknown operation".into()),
        }
        Ok(match RunImage::load(&bytes) {
            Ok(loaded) => {
                assert_eq!(loaded, original);
                "Loaded"
            }
            Err(ImageRefusal::Body { part: "body" }) => "Body",
            Err(ImageRefusal::Length) => "Length",
            Err(ImageRefusal::Digest) => "Digest",
            Err(other) => return Err(other.into()),
        }
        .into())
    }
}

#[test]
fn run_image_paths_match_tlc() -> Check {
    install_deterministic_time_source_for_test(DeterministicTimeSource::new(1_000));
    let source = story(
        CASES
            .into_iter()
            .find(|c| c.name == "wait")
            .ok_or("missing wait")?,
    )?;
    let rows = include_str!("../../tests/fixtures/checkpoint/run_image.rows");
    assert_eq!(rows.lines().count(), 22);
    let paths = tlc_paths::replay(
        rows,
        || Ok(Probe::default()),
        |mut probe, op| {
            let observed = match op {
                "Push" => probe.push(&source)?,
                "Store" => probe.store(&source)?,
                _ => probe.load(op)?,
            };
            Ok((probe, observed))
        },
    )?;
    assert_eq!(paths, 10);
    Ok(())
}

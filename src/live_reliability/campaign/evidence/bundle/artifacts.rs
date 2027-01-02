//! One digested run's artifacts for its content check: listed by their path inside the run
//! directory, and re-read only when its judge needs them. Every re-read file must still be the
//! bytes the bundle digested, and the run's re-read bytes together stay within its bound, so a
//! bundle never holds more than one run's judged files at once.

type Issue = super::Issue;
type Retained = super::super::super::content::Retained;
type Run = super::super::super::bundle::Run<super::super::super::bundle::Artifact>;

pub struct Listed<'a, 'r> {
    run_id: &'a str,
    /// Each listed path inside `<run_id>/` with the digest the bundle binds for it.
    listed: std::collections::BTreeMap<&'a str, &'a str>,
    read: &'a mut super::super::super::bundle::Reader<'r>,
    /// The bytes this run may still re-read.
    remaining: u64,
}

impl<'a, 'r> Listed<'a, 'r> {
    /// The artifacts `run` lists, which digesting already placed inside its run directory.
    pub fn of(run: &'a Run, read: &'a mut super::super::super::bundle::Reader<'r>, judged_bytes: u64) -> Self {
        let listed = run
            .artifacts
            .iter()
            .filter_map(|artifact| {
                let inside = artifact.path.strip_prefix(run.run_id.as_str())?.strip_prefix('/')?;
                Some((inside, artifact.digest_ref.as_str()))
            })
            .collect();
        Self {
            run_id: &run.run_id,
            listed,
            read,
            remaining: judged_bytes,
        }
    }

    pub fn run_id(&self) -> &'a str {
        self.run_id
    }

    /// Every listed path inside the run directory.
    pub fn paths(&self) -> impl Iterator<Item = &'a str> + '_ {
        self.listed.keys().copied()
    }

    /// Every listed file `is_judged` admits, re-read, matched to its digest and counted against
    /// the run's bound. At most the run's listed files, each within the bound.
    pub fn load(&mut self, is_judged: impl Fn(&str) -> bool) -> Result<Retained, Issue> {
        let wanted: Vec<(&str, &str)> = self
            .listed
            .iter()
            .filter(|(path, _)| is_judged(path))
            .map(|(path, digest)| (*path, *digest))
            .collect();
        let (run_id, read, remaining) = (self.run_id, &mut self.read, &mut self.remaining);
        let expected_count = wanted.len();
        let loaded: Retained = wanted
            .into_iter()
            .map(|(path, digest)| {
                let bytes = read(&format!("{run_id}/{path}"))?;
                if super::super::super::digest(&bytes) != digest {
                    return Err(Issue::Digest);
                }
                *remaining = remaining.checked_sub(bytes.len() as u64).ok_or(Issue::JudgedBytes)?;
                Ok((path.to_owned(), bytes))
            })
            .collect::<Result<_, _>>()?;
        debug_assert_eq!(loaded.len(), expected_count);
        debug_assert!(!run_id.is_empty());
        Ok(loaded)
    }

    /// The one listed file `name`, or `None` when the run does not list it.
    pub fn file(&mut self, name: &str) -> Result<Option<Vec<u8>>, Issue> {
        Ok(self.load(|path| path == name)?.remove(name))
    }
}

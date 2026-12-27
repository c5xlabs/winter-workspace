# Releasing

How a maintainer prepares a release candidate, checks it before the tag, promotes it, and recovers from a failure. Back
to the [tooling index](./index.md). [development.md](./development.md) owns what each command and check does. Writing a
note is in [changes/README.md](../../changes/README.md).

An agent stops before the tag. Pushing a tag is the maintainer's act, and nothing here is run to publish.

## Release branch

Release from a branch of its own when `master` must take work that the release leaves out. Without one, prepare the
candidates on `master` and skip this section. Both branches require the same [pre-tag results](#check-before-the-tag),
but on `master` you start the Mac check by hand.

1. **Cut.** Branch `release/X.Y.0` from the `master` commit that holds everything the release needs, and push it.
   Prepare every candidate and the stable version there, as below, and push those commits to it directly: a merged pull
   request gets new commit ids, and the pre-tag check counts only for the exact commit.
2. **Fix.** Land a fix and its note on `master` first. Then copy it to a new branch off the release branch with `git -c
   merge.directoryRenames=false cherry-pick -x <commit>`, and open a pull request to the release branch. The next cut
   there picks up the note. Correct a note that is already cut on the release branch, not on `master`.
3. **Bring back.** Once the stable release is verified, open a pull request to `master` from a new branch off `master`,
   with one commit and no merge:
   - take `changes/X.Y.0/` and `CHANGELOG.md` from the stable tag, with `git checkout vX.Y.0 -- changes/X.Y.0
     CHANGELOG.md`;
   - delete from `changes/unreleased/` each note that `changes/X.Y.0/` now holds, and leave the others pending;
   - set the version to `X.Y.0` and refresh the lockfile as in [Prepare a candidate](#prepare-a-candidate);
   - run `cargo dev notes check`, which fails on a note left in both places.

`master` keeps its version until then, and cuts no notes for the next release before that commit lands. Its next version
is the first candidate of the next release.

If the stable release fails, prepare the version that replaces it on the same branch. Bring back from the tag that was
verified in the end, with the `changes/` directory of every version cut on the branch.

Two traps:

- **Misfiled notes.** A commit that empties `changes/unreleased/`, as a cut does and a bring-back can, looks to Git like
  a renamed directory. A merge, rebase or cherry-pick across it then puts new pending notes under `changes/X.Y.0/`, in
  the wrong release. Git reports a conflict, but the notes check passes on the result. Use the option above for each of
  them, a rebase of an open pull request included, and never merge the release branch into `master`.
- **Deleted branch.** GitHub deletes the head branch of a merged pull request here. Never open one from the release
  branch.

## Prepare a candidate

Start from a clean checkout of the branch to release. Complete the [full gate bootstrap](./development.md#bootstrap),
including the CLI checker, and install the [release tools](./development.md#third-party-notices). Log in to `gh` for
reading only.

1. Check the notes, then cut them under the stable version, even for a candidate:

   ```bash
   cargo dev notes check
   cargo dev notes cut 0.2.0
   ```

2. Set `[workspace.package]` `version` in `Cargo.toml`, which the workspace's own packages inherit, to `0.2.0-rc.1`,
   then refresh the lockfile:

   ```bash
   cargo update --workspace --offline
   ```

3. Commit the notes, the changelog, the version and `Cargo.lock`. Run the full gate and the distribution check:

   ```bash
   cargo dev gate full
   cargo dev dist check
   ```

4. Push the branch and run the pre-tag check.

For a later candidate, run the cut again, raise the number to `rc.2`, and repeat.

## Check before the tag

The `dist` job of `check.yml` must have succeeded on a `push` of the exact commit, in the repository that will receive
the tag, a fork included. Its `cargo dev dist check` covers both required results: the generated workflow matches its
inputs, and the plan publishes prereleases with the expected assets.

Look up the push runs of the full commit SHA, then read the `dist` job of each:

```bash
gh run list --repo <owner/repo> --workflow check.yml --event push --commit <full-sha> --json databaseId
gh run view <run-id> --repo <owner/repo> --json jobs --jq '.jobs[]|select(.name=="dist")|.conclusion'
```

Every such push run must report `success` for `dist`. A manual run cannot replace the push.

Also require `macos` to succeed on the same full SHA in the same repository. A push to `release/**` runs it. On
`master`, open **Actions → check → Run workflow**, select `master` and click **Run workflow**. Open the release push or
manual run, follow its commit link to compare the full SHA, and confirm the `macos` job itself reports `success`.

Stop if either required result is missing, skipped, pending or unsuccessful. A `pull_request` run does not count: it
checks out a merge commit while reporting the branch head's SHA. Repeat both checks if the commit changes.

## Tag

The maintainer tags the checked commit and pushes the tag. An agent stops here.

## Promote

Only the official repository promotes. Start from the highest official candidate of the version, once its release run
has succeeded. Change only the version, setting it to `0.2.0`, and refresh the lockfile with `cargo update --workspace
--offline` as above; cut no notes, since the candidate's are reused. Then repeat the full gate and the pre-tag check on
the new commit. The [release tag check](./development.md#release-tag-check) requires the stable tree to equal the
candidate's apart from those two. For the first stable release, and after a change to how releases are promoted,
published or installed, what both releases must show is `workspace:manual-release-promotion` in the
[verification matrix](../verification/matrix.md).

Once the stable release is published and verified, publish its documentation the same day, by
[Documenting a release](https://github.com/c5xlabs/sites/blob/master/context/documentation.md#documenting-a-release).
The release is not finished before that.

## Recover

The split is `announce`, the job that creates the release.

- **Before `announce`:** nothing is published. Fix the cause on the branch and prepare the next version, as below.
- **During or after `announce`:** the release stays as published. Report the repository, tag, commit, job, target and
  failing asset or command. Never overwrite an asset and never move a tag.

A job that never started because GitHub had no machine for it is not a failed release. It has no steps, and its
annotation says that the job was not acquired by a runner. Rerun it with the same tag, for a candidate or a stable
release, from the run's page on GitHub:

- **While GitHub has no release of the tag:** rerun the failed jobs, if every one of them never started.
- **Once the release exists:** rerun only a `release-install` job, which only reads what is published, or the
  `release-body` job, which only edits the text of the release page.

The `release-body` job may also be rerun when its [`read` or `write` step](./development.md#release-page) failed: it
writes nothing when the text is already right.

Once every job passes, the release run is a success and counts for promotion. Any other failure, one in a step of a
rerun job included, is a failed release: a candidate then needs a higher `rc.N`, and a stable release a new version,
which starts with a candidate.

## Prepare a fork

A fork rehearses a release without the official repository. On the fork only, and never merged back, set the package
repository URL to the fork and regenerate the workflow:

```bash
.tools/bin/dist generate
```

Run the same pre-tag check against the fork. A fork's run never counts for promotion. What the rehearsal must show is
`workspace:manual-release-rehearsal` in the [verification matrix](../verification/matrix.md).

## Evidence and limits

The launcher pin is owned by [development.md](./development.md#clean-install-check). Each target's install record is in
the tagged run's summary.

Only `c5xlabs/winter-workspace` publishes official releases; `paul-gross/winter`, its name before the transfer, never
does. A release shows that the package installs and runs; parity with the Python tool is reviewed separately.

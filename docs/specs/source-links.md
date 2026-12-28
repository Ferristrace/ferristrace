# Source links

Goal
  An exception and a release lead to the code: a stack frame opens its file
  at the right line and commit, a release lists its commits, and an issue can
  be filed on GitHub or GitLab from FerrisTrace.

Context
  #444. A stack trace is the string the sdk recorded, and a release is a
  `service.version`. Neither knows a repository. #443 stores the version of
  the span that threw on its exception event, so a frame can name the commit
  it ran from. ADR 0046.

Glossary
  forge         the site that hosts a repository: GitHub or GitLab, public or
                self-hosted
  source link   what ties a project, or one of its services, to a repository
  runtime root  the folder the code runs from, as frames spell it: `/app`
  source root   the folder of the repository that holds the same code
  tag prefix    what a tag carries before the version: `v` for `v1.4.0`

Invariants
  - A repository url is http or https, holds no credentials, query or
    fragment, and names an owner and a repository.       [type: Repository]
  - A source root stays inside the repository.           [type: SourceRoot]
  - A project has at most one default link and one per service.
                                                          [test: postgres]
  - A link is read and written through the membership of the organisation
    that holds the project.                           [test: domain, api]
  - Only an administrator links or unlinks.           [test: domain, api]
  - A link stores no secret.                             [type: SourceLink]
  - A frame that is not recognised stays text. No link is guessed.
                                                               [test: web]
  - A credential of a forge is sealed at rest and never answered. [part 3]
  - A call to a forge refuses private addresses unless the deployment
    allows them, as a webhook does.                               [part 3]

Decisions
  D1  A service uses its own link, else the default link of its project.
  D2  A frame opens at `vcs.ref.head.revision` of the span, else at
      `service.version` when it is a commit hash, else at the tag made of
      the tag prefix and the version. A version that already starts with the
      prefix is the tag. A span that names neither opens nothing.
  D3  A frame is a link to the forge. FerrisTrace fetches no source, so it
      does not know whether the file exists at that commit.
  D4  GitHub is called as a GitHub App, GitLab with an access token.
  D5  Any member files an issue. The entry goes to the audit log.
  D6  The commit is copied from the span to its exception event at ingest, in
      `span_events.service_revision`, as the version is.
  D7  A path in the runtime root opens under the source root. A relative path
      opens under the source root as it is. Java, Kotlin and Go modules name
      code by package: they open only when the runtime root is a package, like
      `com/acme`. A dependency, built output and a hidden folder stay text.

Out of scope
  - Showing source in FerrisTrace, source maps.
  - Following the state of a filed issue.
  - Frames on the trace page: a span is read without its project, and a trace
    can cross two of them. They stay text.
  - Source links in the organisation export and in the MCP tools.

Parts, one pull request each
  1  Link a repository to a project and to a service, in the settings.
  2  Frames open the file.                                  needs 1
  3  A release lists its commits, forge credentials.        needs 1
  4  File an issue on the forge.                            needs 3

Acceptance, part 1
  @spec-source-1  A member reads the links of a project. A stranger to the
                  organisation is answered 404.
  @spec-source-2  An administrator sets the default link, then the link of
                  one service. Both are listed, the default first.
  @spec-source-3  Setting a link again replaces it.
  @spec-source-4  Removing the link of a service leaves the default one.
  @spec-source-5  A url with credentials, a query, another scheme or no
                  repository is refused with the reason.
  @spec-source-6  A member who is not an administrator changes nothing.
  @spec-source-7  Linking and unlinking are in the audit log.

Acceptance, part 2
  @spec-source-8   A frame of Node, Python, Go, Rust, Ruby, PHP, .NET or Java
                   opens its file at its line, on GitHub and on GitLab.
  @spec-source-9   A frame outside the runtime root, of a dependency or of the
                   runtime itself stays text.
  @spec-source-10  The text of the stack trace is shown unchanged, linked or
                   not.
  @spec-source-11  The page says where frames open, or why none does.
  @spec-source-12  An occurrence names the version and the commit of its span,
                   and nothing when the span says nothing.

Frozen contracts
  GET    /api/orgs/{org}/projects/{project}/source-links
  PUT    same path, body
         {service: string|null, forge: "github"|"gitlab", url,
          tag_prefix, runtime_root, source_root}
  DELETE same path, ?service= for a service, no query for the default
  Every answer: {links: [the body of PUT]}
  An occurrence of an issue gains version: string|null, revision: string|null

Verify (exit)
  cargo fmt --all --check
  cargo clippy --workspace --all-targets -j 2 -- -D warnings
  cargo test --workspace -j 2 --no-fail-fast   (Postgres required)
  cd web && pnpm typecheck && pnpm test && pnpm build

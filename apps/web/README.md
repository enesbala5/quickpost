# Future marketplace

No website or runtime installer yet. The catalog can be built without a submission queue:

1. Page through GitHub repository search for `topic:quickpost-adapter is:public archived:false fork:true` (include forks). Repository name must be `quickpost-adapter-<id>`; the topic is explicit opt-in.
2. Resolve the default branch to a commit SHA and read only root `quickpost.json` at that SHA (64 KiB maximum). Validate against the v1 host manifest rules in `crates/core/src/modules/registry.rs`, including matching the repo-name suffix to the manifest ID. Accept publisher, transform and status. Skip missing, invalid or unsupported manifests. No extra marketplace keys in this strict manifest.
3. List by owner/repo, not ID alone. Show type, destinations, repository description and inspected revision. Treat all metadata as untrusted text. Discovery is not endorsement: never clone and execute commands during indexing, auto-link, or replace a user's existing link on an ID collision. Users review a pinned checkout before explicitly linking.

## First-party distribution

`templates/adapter/`, `adapters/zernio/`, and `adapters/karakeep/` are self-contained repo roots. Cargo embeds Zernio without a checkout hook or network access; Karakeep is optional and explicitly linked. For a release, copy the contents of the corresponding directory into a clean standalone checkout (also remove files retired upstream), review the diff, run `node --test` there, and commit before pushing. Never copy the parent `.git` directory or local environment files. Use `quickpost-adapter-template` for the GitHub template (no discovery topic). Use `quickpost-adapter-zernio` or `quickpost-adapter-karakeep` for their respective adapter repos, adding the discovery topic only when opting in. Review licensing and visibility before publishing.

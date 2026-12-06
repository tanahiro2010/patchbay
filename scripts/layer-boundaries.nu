def main [] {
    let metadata = ^cargo metadata --offline --locked --all-features --format-version 1
    let violations = $metadata | ^jq -r '
        def reachable($edges):
            {seen: [], next: [.]}
            | until(.next == [];
                (.seen + .next) as $seen
                | {seen: $seen, next: (([.next[] | $edges[.][]] | unique) - $seen)})
            | .seen[];

        INDEX(.packages[]; .id) as $packages
        | (.resolve.nodes | map({key: .id, value: [.deps[]
            | select(any(.dep_kinds[]; .kind == null)) | .pkg]}) | from_entries) as $edges
        | .workspace_members[] as $id
        | $packages[$id].name as $layer
        | select($layer == "patchbay-types" or $layer == "patchbay-core" or $layer == "patchbay-ui")
        | (if $layer == "patchbay-ui" then $edges[$id][] else $id | reachable($edges) end) as $dep
        | $packages[$dep].name
        | select(startswith("objc2") or . == "patchbay-audio" or . == "patchbay-display" or . == "patchbay-callback"
            or (if $layer == "patchbay-ui" then . == "libc" else . == "rune" or startswith("rune-") end))
        | "\($layer) depends on \(.)"
    '
    if ($violations | is-not-empty) {
        error make {msg: $'Forbidden normal dependencies:(char nl)($violations)'}
    }
}

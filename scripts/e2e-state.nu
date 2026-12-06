export def has-match [reply: record]: nothing -> bool {
    $reply.ok? == true and $reply.data?.match? != null
}

export def has-text [reply: record, expected: string]: nothing -> bool {
    if not (has-match $reply) { return false }
    let matched = $reply.data.match
    $matched.name? == $expected or $matched.value? == $expected
}

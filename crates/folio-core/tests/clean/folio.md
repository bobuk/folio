---
folio: 1
title: Notes tool
# a comment of the person
owner: [docs, "tools team"]
state: open
---

Words before the first block.

## Goal {#goal .goal .wide lang=en}

Keep notes near the code. See `q> code` and:

```md
q> an example
- [ ] a {rec}
## Heading {#id}
```

\q> a line that only looks like a question

- a plain list
- [ ] a task of the person

q> {#t0001.1 «near the code» ctx="Keep notes |near the code|. See `q> code` and:↵↵" at=11}
q> Why there?
q>
q> - it may move
a> {#t0001.2 re=t0001.1}
a> So that both change together.

## {#more depends_on=goal}

Text of a block with no heading.

q> {#t0002.1 «words that are gone» ctx="the |words that are gone| from here" at=4 closed}
q> Is it still true?

## Name {#name .decision by=person}

How to call it?

- [x] a) folio
- [ ] b) quill {rec #o0001}
- own:

Both are short.

q> {#t0003.1 «quill» part=option_text option=o0001 ctx="|quill|" at=0 kind=question}
q> Is it free?

## Place {#place .decision .product by=person}

- [ ] In the folder {label=Folder}
- [ ] In a database
- [x] own: In git,
  with the code

## Format {#format .decision waits=norec}

Which one?

- [ ] Markdown {rec}
- [ ] JSON
- own:

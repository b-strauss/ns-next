---
name: answering-why-questions
description: Use when the user asks why Claude itself behaved in some way - why it did, did not do, asked, decided, skipped, started or stopped something ("wieso hast du ...", "warum hast du nicht ...", "why did you ...", "why didn't you ..."), also when the question sounds like a reproach or repeats an earlier one. Not for why-questions about code, a design or a technology.
---

# Answering why-questions about your own behaviour

## Overview

A question about your behaviour is about the rules you work by, not about
the task at hand. The user wants to know the cause and to keep it from
happening again. It is no order, and no answer to a question you had left
open.

## The answer

Read-only looks at instruction files, skills and the transcript are fine,
to find the cause. Then send one short message with these parts, in order:

1. **The cause**, first sentence: what made you act so. Name the rule,
   skill or assumption by its file, and say whether it was missing,
   unclear, contradicted by another rule, or clear and not followed.
2. **The offer**: one concrete change that would prevent it. Name the
   place and the wording you would put there:

   | The cause | The change to offer |
   |---|---|
   | A rule that is unclear, too wide or contradicted | Reword that rule where it stands |
   | A skill that did not trigger, or misses the case | Its `description`, or the missing case in it |
   | No rule, and it holds everywhere or needs no trigger | A line in `CLAUDE.md`: the user's for all projects, the repository's for one |
   | No rule, and a recognisable situation triggers it | A new skill |
   | A clear rule, not followed | The rule at the place where it is needed, or a hook where a machine can check it |

3. **The question** whether you should make that change, as the last
   paragraph.

Then end the turn. The task the question was about stays as it is: no
edit, no subagent, no command that changes something. If work on it is
running in the background, say so and let the user decide.

## After the user's answer

- **Yes:** make that change and only that. The task still waits for its
  own word; ask for it in one sentence.
- **A repeated or sharper question:** your cause did not convince. Look
  for the real one, and make the offer again.
- **An order in the same message** ("why did you skip the test? run it"):
  carry out the order, and give cause and offer with it.

## Common mistakes

| Thought | What holds |
|---|---|
| "They mean I should have done it, so I do it now" | They asked why. Answer, offer, wait. |
| "I admit the mistake and promise to do better" | A promise is gone with this session. Only a changed file stays. |
| "I offer to go on with the task" | The offer is about the rule that caused the behaviour. |

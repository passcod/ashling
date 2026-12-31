from dictations import D
INTRO = "This is a transcript of an author dictating a story aloud. Besides the story, they say other things to themselves."
KINDS = [("s", "story", "Text of the story itself: narration or dialogue, including unfinished or misheard sentences"),
 ("n", "note", "The author's own thoughts about the story, its world or its wording, not part of the text"),
 ("i", "instruction", "The author says how the text should be written, punctuated or formatted"),
 ("m", "marker", "The author says who is speaking, or that they are returning to the story or dialogue"),
 ("p", "spelling", "The author spells out a name or word"),
 ("c", "correction", "The author replaces the wording they have just said"),
 ("r", "retake", "The author says a phrase again to get it right, with nothing new")]
AT, BEFORE, AFTER = 12, 6, 3
def passages():
    for d, doc in enumerate(D):
        for first in range(0, len(doc), AT):
            end = min(len(doc), first + AT)
            yield d, "\n".join(f"[{i}] {doc[i][1]}" for i in range(max(0, first - BEFORE), min(len(doc), end + AFTER))), range(first, end)

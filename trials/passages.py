"""Made-up passages as they should be written, and what was heard differently."""
NAMES = "Zuko\nGaoling\nBa Sing Se\nMeng\nKyoshi\nLi\nRoku"
OTHERS = "Tamsin\nOkoro\nWhareora\nIlse\nPell\nDrumlin Head"
# names, as it should be, [(right, heard)], all without its quotation marks when given to a model.
PASSAGES = [
 ("dialogue", OTHERS, 'Ilse put the lamp down on the counter. "You\'re late," she said. "I was going to lock up." Pell shook the rain off his coat and looked at the empty shelves. "The road was out past Drumlin Head," he said. "I had to walk the last four miles." She didn\'t answer him straight away. She thought he looked older than he had in spring.',
  [("Ilse", "Elsa"), ("Pell", "Pel"), ("Drumlin Head", "Drumland Head")]),
 ("no dialogue", OTHERS, 'The harbour at Whareora froze twice that winter. Nobody in the town had seen it happen before, and the old men who claimed otherwise were not believed. Tamsin walked down each morning to look at it. She said very little about it at home, and when her father asked her what the ice was like she told him it was grey.',
  [("Whareora", "Fararoa"), ("Tamsin", "Tamzin")]),
 ("cuts", OTHERS, 'The committee had set out the rules in three distinct areas, and none of them covered boats. Okoro read them through again, as if a clause might appear. In any case, not the harbour master or his deputy had signed the thing, so it was as likely to be a forgery as a law.',
  [("distinct areas", "distinct. Areas"), ("Okoro", "Okoru"), ("as if a clause", "as if. A clause"), ("In any case, not", "In any case Not")]),
 ("trap", NAMES, 'They anchored in the lee of the hill and waited for the wind to drop. The main road was a mile off, and Meng could see lanterns moving along it. Li counted them under his breath. "Fourteen," he said. "That\'s not a patrol, that\'s a wedding." Meng laughed so hard that she had to sit down.',
  [("Meng could", "Maine could"), ("Li counted", "Lee counted"), ("Meng laughed", "Maint laughed")]),
 ("back and forth", NAMES, '"Have you been to Gaoling before?" Meng asked. "Once," Zuko said, "when I was small." "And what did you think of it?" "I thought it was loud." He folded the map along the wrong crease. "I still do." She took the map from him and folded it properly.',
  [("Gaoling", "gardening"), ("Meng", "Meng"), ("Zuko", "Sukho")]),
 ("reported", NAMES, 'He told her that he had never read Kyoshi, which was a lie. She said she didn\'t mind, and that most people in Ba Sing Se hadn\'t either. What bothered him was the word most. If she had said nobody, he could have laughed. He wondered whether Roku had ever been asked, and whether he had lied about it too.',
  [("Kyoshi", "Kiyoshi"), ("Ba Sing Se", "Basingse")]),
 ("rambling", OTHERS, 'So the thing about this chapter is that I don\'t really know, like, where Tamsin is going with it. She she goes to the library because she wants the maps, but then she gets kind of distracted. Maybe she finds the letter there? I should check what I wrote in chapter two. Anyway. Tamsin opened the drawer and there was nothing in it but string.',
  [("Tamsin is", "Tamson is"), ("Tamsin opened", "Tam's in opened")]),
 ("thought and speech", OTHERS, 'Okoro read the letter standing up. It was shorter than he had expected, and it wasn\'t signed. "Well," he said to the dog, "that settles that." The dog, whose opinion had been sought before, went on sleeping. "You could at least pretend," Okoro told it.',
  [("Okoro read", "O'Corro read"), ("Okoro told", "Acoro told")]),
 ("one line each", OTHERS, '"Is that everything?" "Nearly." "What\'s missing?" "You\'ll laugh," Ilse said. "I left the tickets on the table." Pell did not laugh. He looked at the clock over the platform and then at the bags. "We\'ve got nineteen minutes," he said. "I can run."',
  [("Ilse", "Ilsa"), ("Pell did", "Bell did")]),
 ("remarks", OTHERS, 'Tamsin climbed the last of the steps and stopped. Um, I need a better word than stopped. The light was on. She knew she had turned it off, because she always did, and because he had asked her to. Is it too early for this? I think it might be. "Who\'s up there?" she called.',
  [("Tamsin", "Tamzyn"), ("The light", "the light")]),
 ("essay", OTHERS, 'People say that the harbour paid for the town, but the figures don\'t support it. In the years before the bridge, more than half of the money came from the quarry. The question is why nobody wrote that down. One answer is that they did, and that the ledgers were lost in the flood, together with most of what we would like to know about Whareora.',
  [("Whareora", "Farryora"), ("before the bridge, more", "before the bridge. More")]),
 ("said inside", NAMES, 'Zuko wasn\'t sure what to say to that. "I read about it," he said at last, "in a book." It was true, as far as it went. Meng tilted her head. "Which book?" He had known that she would ask. There were four thousand books in the building, and Li could not think of one.',
  [("Zuko", "Zucco"), ("Meng", "Mang"), ("Li could", "Lee could")]),
 ("near misses", NAMES, 'The men had gone by the time Lily came down. Mark was on the main stair with his mending, and the ring of keys lay by the rook on the board. "Mean of them," she said, "to leave you the lee side." Mark shrugged. "Someone has to mind the lines." Guarding the gate was meant to be easy work, but Lin had never found it so. She sat and read until the wind rocked the lamps.',
  [("wind rocked", "wind. Rocked")]),
 ("long speech", NAMES, '"No, no, just the bishop and his clerks, and the men who carried the chairs," said the boy. "They all went over in one boat. I don\'t know why they did that. My uncle says that it was the weather, but my uncle says that about everything. Anyway, we chose another one." He looked pleased with himself. Zuko wasn\'t sure that he should. "You chose a bishop?" "Well, not me. I was four."',
  [("Zuko", "Sukho"), ("one boat. I", "one boat I")]),
 ("explaining", OTHERS, '"The ferry used to go from the other side," Pell explained, pointing with his spoon. "It was before the bridge. There were two of them, and they\'d race. My father lost a hat that way. He never got it back, and he never stopped talking about it." Ilse had heard about the hat. She had heard about it twice that week. "What colour was it?" she asked. "Green. It was a terrible hat. You\'d have liked it."',
  [("Pell", "Pal"), ("Ilse", "Ilsa")]),
 ("speech then remark", NAMES, 'Meng closed the book. "We should go before they lock the doors. I\'ve been locked in once, and there\'s nothing to eat but the glue." I think that\'s funny enough. Okay, and then he answers. "You ate the glue?" "I tasted the glue. There\'s a difference." Then I need something about the lamps, because they\'ve been on the whole time. Meng put out the lamps one after another, and they went down in the dark.',
  [("Meng closed", "Main closed"), ("Meng put", "Maine put")]),
]
def heard(right, changes):
    text = right
    for a, b in changes:
        assert a in text, a
        text = text.replace(a, b, 1)
    return text.replace('"', "")

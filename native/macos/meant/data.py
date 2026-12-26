"""Writes the training lines for meant.bin: label, weight, text. Label 0 is talk, 1 a request,
2 what only makes sense right after one ("the cheaper one").

Requests: MASSIVE 1.0 (Amazon, CC BY 4.0), what people ask assistants in 51 languages, and
requests to a computer made from the patterns below. Talk: Tatoeba (CC BY 2.0 FR), everyday
sentences in the same languages, whole and cut short the way a microphone hears them; and what
people said in the meetings of the AMI and ICSI corpora (CC BY 4.0), cut where the voice pauses.
Hindi also in Latin letters, because that is how speech recognition set to English writes it.

A quarter of the meetings and a part of the Hindi are kept apart, to measure on: meetings.txt,
hindi-talk.txt and hindi-requests.txt in the folder for downloads.

  python3 data.py <folder for downloads> <lines.tsv> [file with sentences to leave out]...
"""
import bz2, collections, html, json, math, os, random, re, sys, tarfile, urllib.request, zipfile

folder, out = sys.argv[1], sys.argv[2]
os.makedirs(folder, exist_ok=True)
random.seed(11)
MASSIVE = "https://amazon-massive-nlu-dataset.s3.amazonaws.com/amazon-massive-dataset-1.0.tar.gz"
TATOEBA = "https://downloads.tatoeba.org/exports/per_language/{0}/{0}_sentences.tsv.bz2"
MEETINGS = {"ami.zip": "https://groups.inf.ed.ac.uk/ami/AMICorpusAnnotations/ami_public_manual_1.6.2.zip",
            "icsi.zip": "https://groups.inf.ed.ac.uk/ami/ICSICorpusAnnotations/ICSI_core_NXT.zip"}
LANGUAGES = """eng spa fra deu ita por rus jpn kor cmn yue ara tur hin nld pol swe dan nob fin ell heb hun ron vie ind tha
ben tam tel urd pes cat zsm tgl slv lvs isl cym afr sqi hye kat aze khm mon mya swh amh jav kan mal ukr ces slk hrv bul mar guj""".split()


def fetch(url, name):
    path = os.path.join(folder, name)
    if not os.path.exists(path):
        urllib.request.urlretrieve(url, path)
    return path


def plain(text):
    return " ".join(re.findall(r"[^\W_]+", text.lower()))


UNITS = """zero one two three four five six seven eight nine ten eleven twelve thirteen fourteen fifteen sixteen seventeen
eighteen nineteen""".split()
NUMBERS = {w: n for n, w in enumerate(UNITS)} | {w: 20 + 10 * n for n, w in enumerate("twenty thirty forty fifty sixty seventy eighty ninety".split())}
NTH = {w: f"{n}th" for n, w in enumerate("fourth fifth sixth seventh eighth ninth tenth eleventh twelfth thirteenth fourteenth fifteenth".split(), 4)}


def digits(text):
    """Numbers the way speech recognition writes them: "six thirty am" is "6:30 am"."""
    words, out, i = text.split(), [], 0
    while i < len(words):
        w = words[i].lower()
        i += 1
        if w not in NUMBERS:
            out.append(NTH.get(w, words[i - 1]))
            continue
        n = NUMBERS[w]
        after = words[i].lower() if i < len(words) else ""
        if n >= 20 and 0 < NUMBERS.get(after, 0) < 10:
            n += NUMBERS[after]
            i += 1
        elif 0 < n <= 12 and NUMBERS.get(after, 0) >= 10:
            n = f"{n}:{NUMBERS[after]}"
            i += 1
        while i < len(words) and words[i].lower() in ("hundred", "thousand") and isinstance(n, int):
            n *= 100 if words[i].lower() == "hundred" else 1000
            i += 1
        out.append(str(n))
    return " ".join(out)


# Devanagari in everyday Latin letters. Where people differ (kareeb, karib), so does this.
CONSONANTS = dict(zip("कखगघङचछजझञटठडढणतथदधनपफबभमयरलवशषसहळ", """k kh g gh n ch chh j jh n t th d dh n t th d dh n p ph b bh m y r l v sh sh s h l""".split()))
DOTTED = {"क": "q", "ख": "kh", "ग": "g", "ज": "z", "ड": "d", "ढ": "dh", "फ": "f"}
VOWELS = dict(zip("अआइईउऊऋएऐओऔऑऍ", "a a i i u u ri e ai o au o e".split()))
SIGNS = dict(zip("ािीुूृेैोौॉॅ", "a i i u u ri e ai o au o e".split()))
USUAL = {"में": "mein", "मैं": "main", "नहीं": "nahin", "यह": "yeh", "वह": "woh", "और": "aur", "हूँ": "hoon", "हूं": "hoon"}


def latin(text):
    def word(m):
        if m[0] in USUAL:
            return USUAL[m[0]]
        # Each sound: its consonants, and its vowel ("" none, None the silent a).
        sounds = []
        for c in m[0]:
            if c in CONSONANTS:
                sounds.append([CONSONANTS[c], None, c])
            elif c == "़" and sounds:
                sounds[-1][0] = DOTTED.get(sounds[-1][2], sounds[-1][0])
            elif c in SIGNS and sounds:
                long = c in "ीू" and random.random() < 0.4
                sounds[-1][1] = {"ी": "ee", "ू": "oo"}[c] if long else SIGNS[c]
            elif c == "्" and sounds:
                sounds[-1][1] = ""
            elif c in VOWELS:
                sounds.append(["", VOWELS[c], c])
            elif c in "ंँ" and sounds:
                sounds[-1][1] = (sounds[-1][1] if sounds[-1][1] is not None else "a") + "n"
        # The silent a is not said at the end of a word, nor between two sounds that have a vowel.
        for i in reversed(range(len(sounds))):
            if sounds[i][1] is None:
                last = i == len(sounds) - 1 and i > 0
                between = 0 < i < len(sounds) - 1 and sounds[i - 1][1] != "" and sounds[i + 1][1] not in ("", None)
                sounds[i][1] = "" if last or between else "a"
        return "".join(a + b for a, b, _ in sounds)
    return re.sub(r"[\u0900-\u0963\u0970-\u097f]+", word, text)


leave_out = {plain(l) for path in sys.argv[3:] for l in open(path, encoding="utf-8")}

# --- Requests to a computer, in English: every pattern with every kind of word it asks for.
WORDS = {
    "app": "Chrome|Firefox|Safari|Slack|Spotify|Notes|Calendar|Mail|Finder|Word|Excel|PowerPoint|Terminal|VS Code|Zoom|Teams|WhatsApp|Telegram|Discord|Photos|Music|System Settings|Calculator|Maps|Messages|Preview|Photoshop|Figma|Notion|Outlook|the browser|my email|the file manager|the text editor|the camera|the app store",
    "site": "YouTube|Amazon|Google|Gmail|Flipkart|Netflix|Reddit|LinkedIn|GitHub|Twitter|Instagram|Facebook|Wikipedia|eBay|Airbnb|Booking|Uber|Zomato|Walmart|Ikea|Google Maps|Google Docs|Hacker News|Pinterest|Twitch|Etsy|the bank website|my blog",
    "buy": "phone case|running shoes|coffee mug|wireless mouse|water bottle|pair of headphones|desk lamp|backpack|notebook|birthday gift|laptop charger|yoga mat|frying pan|rain jacket|toothbrush|dog food|monitor stand|pack of batteries|novel|umbrella",
    "food": "pizza|burger|coffee|sushi|pasta|sandwich|salad|fried rice|noodles|ice cream|curry|cake|two tacos|chicken wings|green tea",
    "who": "mom|dad|Ravi|Sarah|John|Priya|my boss|the team|Alex|my brother|Maria|Kenji|the design channel|my wife|Doctor Lee|everyone",
    "ui": "the search bar|the login button|the first result|the menu|the submit button|the second tab|the checkbox|the send button|the settings icon|the third link|the profile picture|the address bar|the dropdown|the next button|that button|this link|the back button|the image|the plus sign|the last row|the sidebar",
    "file": "the budget spreadsheet|the report|my resume|the presentation|the invoice|the downloads folder|this document|the screenshot|the last file|the photos from yesterday|this folder|the contract|my notes|the selected text|this page|this video|the meeting notes",
    "text": "hello everyone|I will be late|see you tomorrow|thanks for your help|good morning|meeting at five|happy birthday|on my way|please review this|sounds good",
    "ask": "cheap flights to Paris|best restaurants near me|how to tie a tie|weather in London|python tutorial|jobs in Berlin|cute cat videos|the latest news|pasta recipes|used cars|hotels in Goa|train times|a good dentist|football scores|how to learn guitar",
    "song": "some jazz|the next song|my workout playlist|relaxing music|the new album|a podcast|Shape of You|classical music|the first video|old songs|a movie trailer|lofi beats",
    "num": "one|two|three|five|ten|twenty|half|a few",
    "price": "ten dollars|five hundred rupees|fifty euros|a hundred|twenty pounds",
    "colour": "red|blue|black|white|green|yellow|pink|dark",
    "way": "up|down|to the top|to the bottom|left|right|a little|a bit more|to the comments",
    "lang": "Spanish|French|Hindi|German|English|Japanese",
    "clock": "6 am|7 am|8 am|9 am|10 am|6:30|7:30 am|8:15|9 pm|10:30 pm|12:30|5 o'clock|3 pm|4 pm|noon|midnight",
    "count": "2|3|4|5|10|12|15|20|24|30|45|50|100|250|500",
    "year": "2019|2022|2023|2024|2025|2026",
    "nth": "first|second|third|fourth|last|next|other|top|bottom|previous",
    "state": "broken|wrong|missing|empty|overlapping|not loading|disabled|not needed|not working|still loading|gone|cut off|too small|hidden|blank|stuck|frozen|not there|closed|connected|online|ready",
    "time": "at five|tomorrow morning|on Friday|at noon|next week|in ten minutes|tonight",
}
PATTERNS = """open {app}|open {site}|open {app} and open {file}|launch {app}|start {app}|quit {app}|close {app}|close this window|close the tab|close all tabs|close this tab|switch to {app}|go to {site}|go to {site} and search for {ask}|bring up {app}|show me {file}|minimize the window|make the window full screen|hide {app}
click {ui}|click on {ui}|press {ui}|tap {ui}|double click {file}|right click {file}|select {ui}|select all|hover over {ui}|click it|press enter|press escape|hit enter|press command s|check {ui}|expand {ui}
scroll {way}|scroll down {num} times|scroll the page|go back|go back to the previous page|go forward|refresh the page|reload this page|open a new tab|open a new window|open {file}|open this in a new tab|open {file} in {app}|next page|previous tab|zoom in|zoom out
search for {ask}|search {site} for {ask}|search for {ask} on {site}|look up {ask}|google {ask}|find {ask}|find me {ask}|look for a {buy}|find a {buy} under {price}|search for a {colour} {buy}|find the cheapest {buy}|find {file}|show me {ask}
type {text}|type {text} in {ui}|write {text}|write an email to {who}|write a message to {who} saying {text}|enter {text}|fill in the form|fill out this form with my details|put {text} in {ui}|paste it here|paste the link|copy this|copy {file}|copy the text and paste it in {app}|cut this|delete this line|undo that|undo|redo that|replace {colour} with {colour}
send a message to {who}|send {text} to {who}|send {who} a message saying {text}|message {who} {text}|text {who} that {text}|reply to {who}|reply {text}|reply to this email|forward this email to {who}|send {file} to {who}|email {file} to {who}|share {file} with {who}|call {who}|start a video call with {who}|post {text}|mark it as read|archive this email|check my email|read my messages|do I have any new messages|read the last message from {who}
add it to my cart|add this to the cart|add the {colour} one to my cart|put a {buy} in my cart|buy a {buy}|buy this|buy a {buy} on {site}|order {food}|order {food} from {site}|order {num} {food}|order me a {food}|get me a {buy}|remove it from the cart|remove the {buy} from my cart|empty my cart|check out|go to checkout|proceed to payment|track my order|where is my order|change the quantity to {num}|add {num} more|sort by price|sort them by rating|filter by {colour}|compare the first two|apply the coupon|save it for later|show me cheaper ones|show only the ones under {price}
play {song}|play {song} on {site}|play {song} on {app}|pause the video|pause|resume|stop the music|skip this song|next song|play the next one|play it again|turn the volume up|turn it down|mute|unmute|turn up the volume|full screen|make it full screen|exit full screen|skip the ad|like this video|subscribe to this channel|turn on subtitles|play it at double speed|go back ten seconds
save this|save the file|save {file} as a PDF|rename {file}|rename {file} to {text}|move {file} to the trash|move {file} to the desktop|delete {file}|duplicate {file}|create a new folder|make a new document|create a new note|create a note called {text}|make a list of {ask}|print {file}|export {file}|download {file}|upload {file}|attach {file}|zip {file}|sort {file} by date|open the last screenshot|take a screenshot|take a picture of the screen|start recording the screen|empty the trash
book a table for {num} {time}|book a flight to London {time}|book a cab to the airport|find flights to Tokyo {time}|find a hotel in Rome for {num} nights|get directions to the station|how far is the airport|reserve a room {time}|cancel my booking|check in for my flight
add a meeting {time}|schedule a call with {who} {time}|remind me to call {who} {time}|set a timer for {num} minutes|set an alarm {time}|move my meeting to {time}|cancel the meeting {time}|what's on my calendar {time}|when is my next meeting|join the meeting|add this to my calendar
turn on dark mode|turn off the wifi|turn on bluetooth|turn on do not disturb|make the screen brighter|lower the brightness|change the wallpaper|lock the screen|connect to my headphones|check for updates|install the update|restart the computer|shut down the computer|show the desktop|open the settings|change the font size to {num}|how much battery is left|what apps are open
what does this say|what does this page say|what's on my screen|read this page|read this out|summarize this page|summarize {file}|summarize this article|explain this error|explain this to me|translate this to {lang}|translate {file} into {lang}|what does this button do|how do I change the font|what is this|which one is the cheapest|how much does it cost|how much is the {colour} one|is it in stock|what are the reviews like|count the words|fix the spelling|fix this error|make this shorter|make it bold|make the title {colour}|change the colour to {colour}|align it to the left|insert a table|add a new slide|add a row|add a column for the price|draw a {colour} circle|crop this photo|rotate the picture|run the tests|run this command|commit the changes|open the pull request|create a new branch|comment this out|format the code
visit {site}|visit {word}.com|go to {word}.com|open {word}.com|open the website of {word}|open the {word} website|open {word}|open {word} and {word}|tell {who} {text}|tell {who} that {text}|ask {who} if they are free {time}|ask {who} when the report is due|call {who} on {app}|ring {who}|let {who} know that {text}|write a letter to {word}|write a poem about {word}|draft a reply to {who}|type my name|type my address|enter my email|open my profile|show my orders|switch to the other tab|switch to the next window|go to the next slide|go to page {num}|click number {num}|choose the second option|pick the {colour} one|select the last three rows|stop the video|stop playing|stop recording|archive all of them|delete all the spam|unsubscribe me from all of these|find an email from {who}|find the email about {word}|search my email for {word}|search my files for {word}|look for {word}|look for {word} on {site}|search for {word}|find {word}|buy {word}|order {word}|play {word}|play {word} by {word}|show me {word}|show me the way to {word}|what is {word}|who is {word}|where is {word}|how do I get to {word}|how do I make {word}|what is the meaning of {word}|what is the capital of {word}|what is the time in {word}|how old is {word}|define {word}|translate {word} to {lang}|convert {num} kilometres to miles|what is {num} times {num}|how many days until {word}
write to {who}|write to {word}|write {who} {text}|write {who} that {text}|text {who}|email {who}|message {who}|call {word}|reply to {word}|send it to {word}|send this to {word}|send {text} to {word}|wake me up at {clock}|set an alarm for {clock}|set the alarm to {clock}|remind me at {clock} to call {who}|remind me in {count} minutes|notify me {count} minutes before my {clock} appointment|notify me an hour before my meeting|set a timer for {count} minutes|start a timer for {count} seconds|add a meeting at {clock} {time}|i want a meeting at {clock}|what is {count} divided by {count}|what is {count} plus {count}|what's {count} times {count}|{count} plus {count}|how much is {count} percent of {count}|go back {count} seconds|go forward {count} seconds|skip {count} seconds|go to page {count}|go to line {count}|set the volume to {count}|set the brightness to {count} percent|create a folder called {word} {year}|rename it to {word} {year}|show me {word} from {year}|find the {word} from {year}|book a table for {count} at {clock}
i wish to know the weather in {word}|i wish to know who won the match|i wish to know about {word}|i'd like to know about {word}|i want to know more about {word}|what's new in {word}|what is new in {word}|what's new with {app}|what's the latest on {word}|what is the latest news on {word}|let me see my {thing}|let me see {file}|let me hear {song}|which day of the week is the {count}th|what day is it on the {count}th|what's the time in {word}|what time is it in {word}|how is the weather in {word}|will it rain in {word} tomorrow|is it colder than yesterday|where can i find {word}|where can i buy {word}|what is new in {word}|what are the news about {word}|tell me about {word}|tell me something about {word}|tell me a joke|do you know {word}|do you know what {word} is|can you tell me what {word} is|can you tell me what is {word}|can you tell me who {word} is|can you tell me about {word}|who won the match yesterday|who won the match between {word} and {word}|find out who won {word}|how many days are left until {word}|how many people live in {word}|how far is {word} from {word}|how tall is {word}|when was {word} born|when did {word} start|why is {word} famous|why is the {thing} showing an error|is {word} open {time}|is there a {word} near me
check whether the {thing} is {state}|check whether {who} is online|check if the {thing} is {state}|check if there is a new {thing}|empty the recycle bin|choose cash on delivery|choose {word} as the payment method|pay with {word}|add {count} kilos of {food}|add {num} kilos of {word}|get {count} {food}|call my father|call my mother on her mobile|reply with ok {text}|reply with {text}|tell him {text}|tell her {text}|tell them {text}|i need the {file} with the {word}|i need {file}|i want to hear {word}|i want to watch {word}|i want to buy {word}|that is all for now|that's all for now|that is all thank you|stop reading|stop talking|make me some {food}|make {thing} {adj}|make the {thing} {adj}
start a new game|play chess with the computer|make the next move|solve this puzzle|roll the dice|log in|log in to {site}|sign in|sign out|log me out|accept the cookies|dismiss that|close the popup|cancel that|submit the form|confirm|continue|do it|do that again|try again|keep going|show me how to do it|unsubscribe from this list|block this sender|clear the search|clear my history|bookmark this page|open my bookmarks|open the history
draw {draw}|draw {draw} with colours|draw {draw} and {draw}|draw {draw} and colour it|draw a picture of {draw}|make a drawing of {draw}|sketch {draw}|paint {draw}|paint {draw} with colors|draw {draw} in {app}|draw {draw} on {site}|color the {spot} {colour}|colour in the {spot}|make the {spot} {colour}
reply to the last message|reply to the last message with {emoji}|reply to {his} message with something {feel}|reply to the last message from {who}|reply to {who} that {say}|reply to {who} and say {say}|send {who} a message that {say}|send {emoji} to {who}|send a {feel} message to {who}|react to the last message with {emoji}|react to {his} message with {emoji}|delete my last message|delete the last message i sent|delete the message i sent to {who}|edit my last message|unsend the last message|read me the last message from {who}|read the new messages|read the unread messages|check if {who} replied|check whether {who} has answered|check my messages|open the chat with {who}|open {who} chat|keep replying to {who} until i say stop|chat with {who} for me|tell {who} {say}|tell {who} that {say}|ask {who} {what2}|say {say} to {who}|say hi to {who}|wish {who} a happy birthday
play chess|play chess against the computer|play chess on {site}|play a game against the computer|play a game of chess|play tic tac toe with me|play minecraft|start playing a game|keep playing until you win|solve the puzzle of today
"""
WORDS |= {
    "him": "him|him|her|them|{who}", "him2": "{who}", "he": "he|he|she|they", "his": "his|his|her|their", "is2": "is", "has2": "has", "has3": "has", "want": "wants|needs|thinks|is doing|wants to eat", "reply2": "replies|answers|writes back|sends something", "send2": "sends|writes",
    "say": "i am good|i am good what about you|i am busy|i am busy right now|i will come tomorrow|i am running late|i can't make it|i am not coming|yes|no|okay|thank you|good morning|good night|sorry|call me later|i am on my way|how are you|how are you doing today|we can meet at five|it is done|i will check and tell you|let's meet tomorrow|i am in a meeting|no problem|see you soon|happy birthday|it was fun|i liked it|i will send it later|the work is done|all good",
    "do2": "wait|call me|come early|send it again|check the mail|bring it|come tomorrow|join the call", "what2": "how {he} is doing|how {he} is|where {he} is|when {he} is free|what {he} is doing|what happened|what time it is there|if the work is done|about the meeting|about the report|how was the day|to call me|to send it again",
    "emoji": "a heart|a thumbs up|a smiley|a laughing emoji|a thumbs up emoji|a heart emoji|a fire emoji|an emoji|a gif", "feel": "funny|nice|polite|short|formal|sweet|different|friendly|new|better|simple|casual",
    "draw": "a cat|a dog|a house|a tree|the sun|a sun|a car|a flower|a bird|a fish|some clouds|a mountain|a river|a boat|a face|a star|some grass|a boy|a girl|a robot|a heart|a rainbow|an elephant|a horse|a bridge|a moon", "part": "whiskers|some whiskers|a tail|two eyes|a hat|ears|legs|a nose|a mouth|a smile|wings|windows|a door|a roof|a chimney|wheels|hair|a long tail|a bigger head",
    "spot": "background|sky|grass|roof|door|cat|dog|sun|tree|border|nose|text|house|car|flower|head|body|tail|ground|water|heart", "spot2": "eyes|legs|ears|windows|wheels|whiskers|colours|wings|leaves|hands",
    "piece": "knight|bishop|queen|pawn|rook|king", "kind": "pdfs|screenshots|photos|videos|old ones|big ones|duplicates|images|zip files|documents|empty ones|unread ones",
}
# Anything at all can be opened, found or asked about: words of everyday sentences stand for it.
patterns = [p for line in PATTERNS.split("\n") for p in line.split("|")]
BEFORE = [""] * 9 + ["please ", "can you ", "could you ", "can you please ", "would you ", "i want you to ", "i need you to ", "now ", "go ahead and ", "just ", "help me ", "let's ", "quickly ", "i want to ", "i'd like to ", "i need to "]
AFTER = [""] * 9 + [" please", " for me", " now", " again", " right now", " here"]


with bz2.open(fetch(TATOEBA.format("eng"), "eng.bz2"), "rt", encoding="utf-8") as f:
    common = [w for l in f if random.random() < 0.05 for w in re.findall(r"[A-Za-z]{4,}", l)]
WORDS["word"] = "|".join(random.sample(sorted(set(common)), 4000))


def fill(text):
    """Every slot, also those inside of what fills one."""
    while "{" in text:
        text = re.sub(r"\{(\w+)\}", lambda m: random.choice(LISTS[m[1]]), text)
    return text


def one():
    return fill(random.choice(patterns))


# Any action on any thing of a computer; and the same things in talk that asks for nothing.
DO = "open|close|create|make|delete|remove|insert|add|merge|split|align|highlight|mark|rename|move|copy|export|import|download|upload|attach|print|scan|connect|disconnect|turn on|turn off|enable|disable|increase|decrease|change|set|update|check|compare|find|show|hide|sort|filter|lock|unlock|share|send|forward|approve|reject|accept|submit|cancel|schedule|pay|renew|track|edit|save|replace|clear|empty|pin|resize|crop|preview|translate|summarize|explain|read|list|count|calculate|format|refresh|restart|start|stop|mute|minimize|maximize|generate|convert|draw|fill in|look at|go to|bring up|pull up|get|give me|switch to|push|review|resolve|install|uninstall|log in to|test|fix"
THING = "window|windows|tab|tabs|folder|file|files|document|spreadsheet|sheet|table|row|column|cell|chart|graph|slide|slides|picture|photo|image|video|page|website|site|link|button|menu|form|field|box|list|comment|comments|message|messages|email|emails|chat|conversation|contact|calendar|event|meeting|invite|reminder|alarm|note|notes|draft|attachment|invoice|bill|payment|order|ticket|booking|subscription|account|password|profile|settings|wifi|vpn|bluetooth|printer|screen|display|volume|brightness|keyboard|language|font|layer|frame|shape|text box|paragraph|heading|sentence|word|line|code|branch|pull request|commit|build|server|database|script|error|log|report|summary|results|options|prices|reviews|playlist|song|channel|podcast|subtitles|map|route|address|language|theme|version|update|backup|trash|cart|wishlist|coupon|statement|balance|portfolio|application|certificate|licence|assignment|chapter|lesson|quiz|score|game|level"
WHICH = "the|the|the|this|this|that|a|a new|my|the last|the first|the next|all the|these|the other|the selected"
WHERE = [""] * 6 + [" to the end", " at the top", " in this document", " below the header", " from yesterday", " to the group", " as a pdf", " by date", " called budget", " with {who}", " to {who}", " in {app}", " on {site}", " by ten percent", " to {colour}", " {time}", " and tell me the total", " for this month"]
TALK = """did you {do} {t}|have you seen {t}|i already sent {t}|he forgot {t}|she said {t} is ready|{t} is not working|{t} is broken again|my {n} crashed yesterday|we need to talk about {t}|i lost {t}|where did you put {t}|who changed {t}|{t} was fine this morning|they never answered {t}|i was looking at {t} when you called|you should {do} {t} yourself|he told me to {do} {t}|i don't like {t}|{t} looks nice|what happened to {t}|we can {do} {t} later|she wants to {do} {t}|i will {do} {t} tomorrow|don't forget {t}|did they {do} {t}|why is {t} so expensive|{t} costs too much|i hate {t}|let me {do} {t} first|the {n} and the {n} are different|as you can see {t} is here|you have to {do} {t} before friday|nobody uses {t} anymore|i think {t} is wrong|{t} arrived late|he is always on his {n}|can you send me {t} when you get time|can you share {t} when you are free|could you send me {t} by tomorrow|please send me {t} before the call|will you send me {t} later|can you {do} {t} by end of day|let me know when {t} is ready|i want to know what he did with {t}|i want to know why {t} is late|i'll send you {t} in a minute|i will share {t} after the call|can we {do} {t} tomorrow|shall we {do} {t} together|when can you send {t}|are you free to look at {t}|who is going to {do} {t}""".split("|")


def action():
    thing = random.choice(WHICH.split("|")) + " " + random.choice(THING.split("|"))
    return fill(random.choice(DO.split("|")) + " " + thing + random.choice(WHERE))


def small_talk():
    def thing(_):
        return random.choice(WHICH.split("|")) + " " + random.choice(THING.split("|"))
    text = re.sub(r"\{t\}", thing, random.choice(TALK))
    return re.sub(r"\{n\}", lambda _: random.choice(THING.split("|")), re.sub(r"\{do\}", lambda _: random.choice(DO.split("|")), text))


# Only right after a request: a choice, a change, a complaint, a question about what was done.
MORE = """no|no wait|wait|not that|not that one|not this one|no not that|no the other one|the other one|the first one|the second one|the third one|the last one|the next one|another one|a different one|the {adj} one|the {adj} one instead|the {colour} one|the one on the left|the one at the top|the one from {word}|the one with the best rating|in {colour}|in {colour} instead|size {num}|{num} of them|make it {num}|make that {num}|make it {adj}|{adj} please|a bit {adj}|a little {adj}|much {adj}|not so {adj}|too {adj}|it is too {adj}|that is too {adj}|more|less|a bit more|a little less|once more|again|try again|do it again|once again|go on|go ahead|yes go ahead|yes do it|yes please|yes that one|yes the {colour} one|yes confirm|okay do that|keep going|continue|next|previous|back|go back|go back one step|undo that|put it back|leave it like that|that is wrong|this is wrong|wrong one|wrong page|wrong {thing}|that is the wrong {thing}|that is not what i asked|that's not what i meant|i meant {word}|i meant the {adj} one|i said {word}|i said {word} not {word}|no i said {word}|i wanted the {adj} one|i wanted {word}|it should be {word}|not {word}|not in {app}|not on {site}|on {site} instead|in {app} instead|in {app} not {app}|use {app}|use the other {thing}|use {site} instead|{word} instead|with {word}|without {word}|with extra {word}|only {word}|only the {adj} ones|only the ones under {price}|under {price}|from {word}|for {num} people|for tomorrow|{time}|{time} instead|to {who}|to {who} too|and to {who}|and a {buy}|and {food}|and {num} {food}|and also {word}|also {word}|also add {food}|also a {buy}|add one more|one more|{num} more|and then {act}|and {act}|now {act}|then {act}|also {act}|actually {act}|actually {word}|no {act}|no just {act}|instead {act}|{act} instead|don't {act}|do not {act}|don't do that|don't buy it|don't send it yet|don't close it|stop doing that|why did you {act}|why did you do that|why are you {doing} it|what are you doing|what did you do|what happened|who is this|who is that|what is this|what is that|what does this mean|what does that mean|who is he|who is she|why is that|how so|is that true|are you sure|did it work|did you send it|did you find it|is it done|are you done|where are you|how much is it|how much was it|is it {adj}|is there a {adj} one|which one is {adj}|what does it say|show me|show me more|show me the others|show me the {adj} ones|let me see it|can you see it|do you see it|a {adj} one|find a {adj} one|find another|something {adj}|anything {adj}|it did not work|it is not working|it is still loading|the page is empty|it closed|nothing happened|scroll more|lower|higher|louder|quieter|bigger|smaller|faster|slower|the subject is {word}|my name is {word}|the address is the same|same as before|same as last time|use my home address|put {word} first|change it to {word}|call it {word}|name it {word}|skip that|skip it|never mind that|forget the {thing}|leave out {word}|remove {word}|without the {thing}|in {lang}|in {lang} please|say it in {lang}|to the left|to the right|a bit {way}|{way}
the {nth} {thing}|the {nth} one please|choose the {nth} {thing}|the {adj} {thing}|{adj} size not {adj}|the {adj} option|the {adj} option is fine|the {adj} one is better|the {adj} one is fine|the one {time}|the morning one|the evening one|the later one is better|the earlier one|the window seat if possible|same {thing} as last time|same {thing} as before|and the {thing} is {word}|i said the {colour} {buy}|i said the {nth} {thing}|{count} of those|only the {word} {food}|no {food}|put it on the left side|put it on the right|put it at the {nth}|put it in the middle|move it {way}|a little more {way}|more to the left|bring it back|bring it up again|{adj} than that|{adj} than this|do the same for the {nth} {thing}|do the same with the {nth} {thing}|do that for all of them
now the {thing} is {state}|the {thing} is {state}|that {thing} is {state}|this {thing} is {state}|the {thing} are {state}|why is the {thing} {state}|why is the {thing} so {adj}|why is it {state}|why is it so {adj}|why did this fail|why did it stop|why are you {doing} so many {thing}|that is not the {adj} {thing}|this is not the {adj} {thing}|this is not the right {thing}|i can't see it|i can not see the {thing}|i don't see it|i can't find it|where is it|where did it go|is that all|that's enough|that is enough now|enough|okay enough|hold on|hold on a second|wait a moment|wait a second|one moment|keep on waiting|not now|not yet|don't submit it yet|no don't {act}|before that {act}|after that {act}
what did you do just now|did you finish|did you finish it|are you finished|how long does it take|how much longer|how far are you|say that again|say it again slowly|read it again|read that again|repeat that|tell me more|tell me more about it|try the {nth} {thing}|try another {thing}|find another {thing}|look somewhere else|search again|check again|never mind {act}|choose the {adj} {thing}|take the {adj} one|take the {nth} one|i'll take that one|i'll take the {adj} one|that one please|that one is fine|that's the one|yes exactly|yes like that|perfect now {act}|good now {act}|great now {act}|thanks now {act}|okay now {act}|okay next|next step|do the next step|open it|close it|minimize it|delete it|send it|save it|share it|print it|copy it
it's {word} not {word}|it is {word} not {word}|the name is {word}|spelled {word}|i am asking about {word}|i was asking about {word}|i mean {word}|i mean the {thing}|what about {word}|what about the {nth} one|what about {time}|and what about {word}|how about {word}|why not|who is that|what is that|what does that mean|and why is that|when was that|how do you know that|tell him {text}|tell her {text}|make it {count}|make that {count}|{count} not {count}|at {clock}|at {clock} not {clock}|make it {clock}
yeh wala nahin|yeh nahin|yeh wala nahi doosra wala|doosra wala|dusra wala|doosra wala dikhao|pehla wala|aakhri wala|sasta wala|sabse sasta wala|bada wala|chhota wala|neela wala|kaala wala|aur dikhao|aur neeche|thoda neeche|thoda upar|upar karo|neeche karo|wapas jao|peeche jao|ruko|ruk jao|ruko zara|bas karo|phir se karo|dobara karo|phir se|dobara|isko hatao|isko hata do|yeh hata do|isko bhi daal do|ek aur daal do|ek aur|do kar do|teen kar do|haan yahi|haan yahi wala|haan kar do|haan bhej do|bhej do|mat bhejo|abhi mat bhejo|kar do|mat karo|yeh galat hai|galat hai|yeh nahin chahiye|mujhe yeh nahin chahiye|{word} nahin {word}|maine {word} bola tha|maine {word} kaha tha|{word} wala|{colour} wala|ab {word} kholo|ab isko band karo|ab save karo|kya hua|ho gaya kya|ho gaya|kitna hai|kitne ka hai|kaunsa hai|yeh kya hai|iska matlab kya hai""".replace("\n", "|").split("|")
ADJECTIVE = "cheaper|cheapest|bigger|smaller|larger|newer|newest|older|better|best|darker|lighter|longer|shorter|faster|slower|louder|quieter|higher|lower|closer|wider|spicy|simple|formal|available|free|big|small|long|short|fast|slow|loud|dark|bright|expensive|cheap|early|late"


WORDS |= {"thing": THING, "adj": ADJECTIVE}
LISTS = {k: v.split("|") for k, v in WORDS.items()}


def follow():
    text = random.choice(MORE)
    text = text.replace("{act}", random.choice([one, action])()).replace("{doing}", random.choice(["opening", "closing", "clicking", "deleting", "changing", "typing", "sending"]))
    text = re.sub(r"\{adj\}", lambda _: random.choice(ADJECTIVE.split("|")), re.sub(r"\{thing\}", lambda _: random.choice(THING.split("|")), text))
    return fill(text)


# How people go on with a chat, a picture, a game, some files or a page they have had something done with, and
# what they say when it went wrong. Much of it is said to people as well ("ask him how he is doing").
GOES_ON = """tell {him} {say}|tell {him} that {say}|tell {him} to {do2}|tell {him} thanks|tell {him} {say} from my side|now tell {him} {say}|and tell {him} {say}|ask {him} {what2}|ask {him} if {he} {is2} free|ask {him} what {he} {want}|now ask {him} {what2}|ask {him} the same|ask {him} again|say {say}|say {say} to {him}|say hi to {him}|say something {feel}|say something back|say sorry|say thank you|say good morning back|just say {say}|just say {say} to {him}|write {say}|write to {him}|write to {him} that {say}|write {him} that {say}|write something {feel}|write back|write back to {him}|answer {him}|answer {him} back|answer that|answer that message|reply|reply to {him}|reply to that|reply to this|reply to {his} message|reply to {his} message also|reply with something {feel}|reply with {emoji}|reply {say}|keep replying|keep replying to {him}|keep replying until i say stop|keep talking to {him}|keep chatting with {him}|talk to {him} for me|talk to {him} like me|chat with {him}|send {him} {say}|send {him} a message|send {him} something {feel}|send {him} a {feel} message|send {him} another message|send {him} a different message|send {him} a new message|send {him} {emoji}|send {emoji}|send the message|send that message|send it|send it now|send it again|send it to {him}|send it to {him} also|send the same to {him}|send that to {him} too|and the same to {him}|the same to {him}|same to {him}|{him2} also|{him2} too|also to {him}|and {him2}|now {him2}|to {him} also|react with {emoji}|react to {his} message with {emoji}|react to that|like {his} message|delete the last message|delete that last message|delete that message|delete this message|delete the message you sent|delete the message that you just sent|delete your last message|delete my last message|delete both messages|unsend it|unsend that|edit that message|edit the last message|remove that message|forward it to {him}|forward that to {him}|{he} {has2} sent a new message|{he} sent something|{he} replied|{he} {has2} replied so answer {him}|{he} {has2} sent a new message so reply to that|{he} said {say} so say something back|{he} wrote something|check if {he} replied|check if {he} {has2} replied|check if {he} said something|check what {he} wrote|check {his} message|see what {he} said|see if {he} replied|wait for {his} reply|wait until {he} {reply2}|wait for {him} to reply|when {he} {reply2} answer {him}|if {he} {reply2} answer {him}|if {he} {send2} a new message reply to that|if {he} {send2} something reply to it also|tell me when {he} {reply2}|let me know when {he} {reply2}|what did {he} say|what did {he} write|what did {he} send|what does {he} say|what is {he} saying|what was {his} last message|did {he} reply|did {he} say anything|did {he} answer|{has3} {he} replied|{has3} {he} seen it|read {his} message|read {his} last message|read me {his} last message|read me what {he} wrote|read the last message|read the whole chat|who else wrote|who sent that|who wrote that|open {his} chat|go to {his} chat|show me {his} messages
add {draw}|add {draw} too|add {draw} next to it|add {draw} below it|add {draw} on the left|add {draw} in the corner|and {draw}|and {draw} in the corner|and {draw} next to it|now {draw}|now {draw} with {draw}|now add {draw}|now draw {draw}|draw {draw} too|draw {draw} next to it|draw {draw} on it|draw {draw} on this|draw {draw} in there|draw {draw} there|draw {draw} on it with colours|draw {draw} with some colors|draw {draw} with colours and everything|draw it again|draw it properly|draw something else|put {draw} there|put {draw} below it|put {draw} next to the {spot}|give it {part}|give it {part} and {part}|give {him} {part}|make the {spot} {colour}|make the {spot} bigger|make the {spot} smaller|make {part} longer|make it {colour}|make it look better|make it look real|make it more {colour}|color it|colour it {colour}|color the {spot}|color the {spot} {colour}|colour the {spot} {colour}|change the {spot} to {colour}|change the {spot} color|change its color|fill it with {colour}|fill the {spot} with {colour}|fill the colours|fill in the colors|paint the {spot} {colour}|where is {part}|where are the {spot2}|the {spot2} are missing|the {spot} is missing|the {spot} is too big|the {spot} is too small|the {spot} looks wrong|the {spot} is the wrong colour|it has no {spot2}|it's too small|it is too small|it's too big|it's too dark|it's not {draw}|it is not {draw}|that's not {draw}|that doesn't look like {draw}|that does not look like {draw}|it doesn't look like {draw}|this looks like {draw}|i said {draw}|i said {draw} not {draw}|i asked for {draw}|i asked you to draw {draw}|i wanted {draw} not {draw}|you drew {draw}|you didn't fill the colors|you did not colour it|you forgot the {spot}|you forgot the {spot2}|you forgot {part}|a bit bigger|a little bigger|a bit smaller|a little darker|bigger|more {colour}|more colours|less {colour}|remove the {spot}|remove {part}|erase it|erase that|erase everything|remove everything|remove everything and start again|clear it|clear everything|clear the canvas|start over|start again|start from the beginning|do another one|one more like this|one more|another one like that|the same but {colour}|the same but bigger
play again|play it again|play one more|play one more game|play another game|let's play again|let's play one more|one more game|one more time|one more round|another game|another round|again but faster|start another game|start a new game|resign|resign and start a new game|rematch|play as black|now play as black|play as white|play against the computer|play against a harder bot|play against someone else|this time against a harder bot|this time play as black|make your move|make the next move|your move|your turn|it's your turn|it is your turn|your turn now|next move|next move please|play the next move|play better|play faster|play properly|play it properly|play until you win|keep playing|continue playing|continue the game|finish the game|take the {piece}|take his {piece}|take the {piece} with the {piece}|take it with the {piece}|move the {piece}|move your {piece}|move the {piece} back|save the {piece}|watch the {piece}|don't lose the {piece}|why did you lose the {piece}|why did you move the {piece}|why did you give away the {piece}|you lost|you lost the {piece}|you are losing|you're losing|you are winning|you won|did you win|who won|who is winning|what is the score|what's the score|what level is it|a harder one|an easier one|a harder level|go left|go right|go up|go down|jump|turn left|turn right|attack|run|build a house|collect some wood|get some wood|kill it|go inside|go back inside
delete the old ones|delete the {kind}|delete the ones from last year|only the {kind}|only the ones from today|keep only the {kind}|keep the {kind}|just the {kind}|the {kind} too|the {kind} also|move the {kind} into a folder|move the {kind} to the desktop|move them there|move them to a new folder|put them on my desktop|put them in a folder|put them in one folder|put them back|put it back|put it there|put it on my desktop|sort them|sort them by date|sort them by size|sort them by price|sort by price|rename them|rename it|rename it to {word}|zip them|open it|open them|open the first one|open the biggest one|what is the biggest one|which is the biggest|which one is the oldest|which one is the newest|which ones are old|what is in it|what's in it|what is inside|how many are there|how many are left|how many {kind} are there|how big is it|how large are they|is there anything from last week|is there anything else|is there more|are there more|are there any {kind}|are there any with {word}|are there any in {colour}|is there one in {colour}|do they have it in {colour}|something cheaper|something bigger|something else|something better|something like this|something in {colour}|in size large|in size medium|in {colour}|in {colour} please|in a bigger size|with free delivery|not that one the {colour} one|which one has the best rating|which one is better|which one would you take|which one is the best|how much is it|how much is the delivery|how much is that together|what does it cost|when does it arrive|add the first one|add the second one|add two of them|add both|take the first one|take the cheaper one|take that one|take both|remove the last one|remove one of them|show me something else|show me more|show me others|show me cheaper ones|show me the reviews|show me the first one|i don't want this one|i don't like it|i don't like this one|i like the first one
that's wrong|that is wrong|this is wrong|it's wrong|wrong|that was wrong|you are wrong|that's not right|that is not right|that's not it|that is not it|that's not what i asked|that's not what i said|that is not what i meant|that's not what i wanted|i didn't say that|i did not say that|i didn't ask for that|i never said that|it's not working|it is not working|it's still not working|it doesn't work|it does not work|it didn't work|that did not work|that didn't work|nothing happened|nothing is happening|it did nothing|nothing changed|it's stuck|it is stuck|are you stuck|you are stuck|it's still loading|it is still loading|it stopped|why did you stop|why have you stopped|don't stop|don't stop now|you stopped|you forgot to send it|you forgot to save it|you forgot one|you forgot something|you forgot the last one|you missed one|you missed two|you missed the last one|you missed something|you skipped one|you didn't send it|you did not send it|you didn't finish|you didn't finish it|you did not finish it|you didn't do it|you did not do anything|you did it twice|you sent it twice|you sent the wrong one|you sent it to the wrong person|you opened the wrong one|you opened the wrong app|you opened the wrong page|you clicked the wrong button|you closed it|you broke it|you made a mistake|there is a mistake|there is a mistake in it|fix it|fix that|fix this|fix the mistake|correct it|correct that|do it properly|do it right|do it right this time|do it again|do it again but better|do it again but faster|do it once more|do it like before|make it like before|put it like it was|not like that|not like this|not like before|not the same as before|don't do that|don't do that again|don't do it again|don't send the same thing again|don't send it|don't send it yet|don't send anything|don't send anything more|don't open it|don't close it|don't delete it|don't touch that|don't change anything|stop doing that|why are you {doing} the same thing again|why are you {doing} the same message again and again|why did you {act}|why did you do that|why did you do this|why did you open that|why did you close it|why did you send that|why is it so slow|why is it taking so long|why are you so slow|what is taking so long|that was slow|that was too slow|you are slow|you are too slow|be faster|be quick|faster please|do it faster|do it quickly|hurry up|quick|slow down|not so fast|wait for me|what are you doing|what are you doing now|what are you waiting for|what happened|what happened now|what is the problem|what went wrong|what did you {do2}|what did you change|what did you write|what did you send|what did you find|are you there|hello are you there|are you listening|are you still there|are you working on it|are you done|are you done with it|are you doing it|can you hear me|can you hear me now|did you hear me|did you hear what i said|did you get that|did you understand|did you understand me|did you do it|did you send it|did you save it|did you find it|did you delete it|is it done|is it sent|is it saved|is it ready|is it finished|is it working|is it open|i said {say}|i said {act}|i told you to {act}|i asked you to {act}|i want you to {act}|i want you to do it again|i want you to do the same|i want you to {act} also|i need you to {act}|i meant the {colour} one|i meant the other one|i was talking to you|i am talking to you|now you can continue|you can continue|continue|continue with that|continue with the next one|carry on|go on|go ahead|keep going|leave it|leave it like that|leave that|leave it i will do it|let it be|forget it|forget that|forget about that|i will do it myself|i'll do this part|wait i will do this|wait let me do it|not now|do it later|later|that's it|that's enough|that is enough|enough|it's okay leave it|it looks nice now save it|it's good now save it|good now save it|good now send it|perfect now {act}|nice now {act}|great now {act}|good and now {act}|okay now {act}|and now {act}|now {act}|then {act}|after that {act}|and also {act}|also {act}|{act} also|{act} too|{act} as well|{act} instead|no {act}|no no {act}|no not this one {act}|no don't {act}|i said {act} not {act}|do the same for the other one|do the same for the rest|do the same thing for {him}|do the same with the others|do the rest|do the rest too|do the remaining ones also|do all of them|do the others too|do the next one|complete the remaining work|finish it|finish the rest|finish what you started
make it shorter|make it longer|make it more {feel}|make it sound {feel}|make it sound better|make it simple|make it bold|make it one line|write it again|write it better|write it in {lang}|write it in simple words|rewrite it|rewrite the first line|say it in {lang}|translate it|translate that|translate it to {lang}|now in {lang}|the same in {lang}|add a greeting|add my name|add my name at the end|add one more line|add a line at the end|remove the last line|remove the first line|remove that word|change the title|change the title to {say}|change that word|change it to {say}|change {word} to {word}|there is a spelling mistake|there is a typo in the second line|fix the spelling|fix the grammar|read it to me|read it out|read the first line|read the last line|what does it say|what does it say at the bottom|what does the first one say|how long is it|how many words is it|play something else|play something slower|play another one|not this song|not this song the other one|skip this one|the next one please|who sang this|what song is this|louder|a bit louder|a little louder|turn it down a little|turn it up a bit|the text is too small|it's too loud|it is too quiet|take me back|take me back to the first page|take me to the next page|go back to the first one|go back to where we were|go to the next one|open it in the browser|not in the app|not in the app in the browser|not the app the website|open the website not the app|i said the website not the app|i said {site}|in the browser|on the website|on {site}|on {site} not {site}|and what about tomorrow|what about tomorrow|and the day after|and next week|and on sunday|and in {word}|also for next week|now for {word}|the same for {word}|same thing for {word}"""
goes_on = [p for line in GOES_ON.split("\n") for p in line.split("|")]


def goes():
    text = random.choice(goes_on).replace("{act}", random.choice([one, action])()).replace("{doing}", random.choice(["sending", "opening", "closing", "clicking", "deleting", "typing", "doing", "drawing", "writing", "playing"]))
    return fill(text)


def request():
    text = random.choice(BEFORE) + random.choice([one, one, action])() + random.choice(AFTER)
    while random.random() < 0.3:
        text += random.choice([" and ", " and then ", " then ", ", "]) + one()
    return text


LATER = "in {n} hours|in {n} minutes|after {n} hours|after {n} minutes|in an hour|after an hour|in half an hour|after some time|at {n}|at {n} pm|at {n} in the morning|tomorrow|tomorrow at {n}|tomorrow morning|tonight|tonight at {n}|this evening|every day at {n}|every morning|on monday|on friday at {n}|next week|at midnight|at noon".split("|")
TOLD = "we send it to {who}|i will send it|i'll call {who}|she will call me|he said he would come|they are leaving|we have a meeting|the train leaves|i have to be there|we got the food|it starts|i was still at work|we finally left|my flight is|he sends me a message|you said you would send it|i need to pick up {who}|we are going to the cinema|it will be ready|i open the shop|they close the office|{who} is coming over|the shop closes|i usually wake up|we can talk about it|let's have dinner|i wrote to {who}".split("|")
BAAD = "{n} ghante baad|{n} minute baad|ek ghante baad|thodi der baad|kal subah|kal subah {n} baje|shaam ko {n} baje|raat ko {n} baje|aaj raat ko".split("|")
BHEJ = "ye message bhej dena|{who} ko message bhej dena|{who} ko hi bhej do|{a} khol dena|{a} khol do|mujhe yaad dila dena|gaana chala dena|ye kaam kar dena|alarm laga do|email bhej dena|ye approve kar dena".split("|")
HOGA = "milte hain|main nikal raha hoon|wo aa raha hai|meeting hai|hum khana khayenge|main ghar pahunch jaunga|train hai|usne mujhe message bheja tha|baat karte hain|sab log aa jayenge|main so gaya tha".split("|")


def spell(when):
    return when.replace("{n}", random.choice("one two three four five six seven eight nine ten eleven twelve fifteen twenty thirty".split()))


# --- The same in other languages; {a} an app or a site, {q} something to look for.
OTHERS = {
    "hi": "{a} खोलो|{a} खोलो और {q} ढूंढो|{a} बंद करो|{q} चलाओ|गाना चलाओ|गाना बंद करो|अगला गाना लगाओ|नीचे स्क्रॉल करो|ऊपर जाओ|वापस जाओ|पहले वाले पर क्लिक करो|{q} सर्च करो|इसे कार्ट में डालो|{q} ऑर्डर करो|मां को मैसेज भेजो|इसे कॉपी करो|यह ईमेल भेज दो|नया टैब खोलो|यह पेज पढ़ो|आवाज़ बढ़ाओ|स्क्रीनशॉट लो|इसका अनुवाद करो|मुझे सबसे सस्ता दिखाओ",
    "hi-latn": "{a} kholo|{a} khol do|{a} kholo aur {q} search karo|{a} band karo|{q} chalao|gaana chalao|gaana band karo|agla gaana lagao|neeche scroll karo|upar jao|wapas jao|pehle wale pe click karo|{q} dhoondo|isko cart mein daalo|{q} order karo|mummy ko message bhejo|isko copy karo|ye email bhej do|naya tab kholo|ye page padho|awaaz badhao|screenshot lo|sabse sasta wala dikhao",
    "es": "abre {a}|abre {a} y busca {q}|cierra {a}|busca {q}|busca {q} en {a}|pon música|pon {q}|para la música|siguiente canción|baja la página|desplázate hacia abajo|vuelve atrás|haz clic en el primer resultado|haz clic en el botón|añádelo al carrito|pide {q}|envía un mensaje a mamá|escribe hola a todos|copia esto|abre una pestaña nueva|cierra la pestaña|lee esta página|resume esta página|sube el volumen|haz una captura de pantalla|traduce esto al inglés|enséñame el más barato",
    "fr": "ouvre {a}|ouvre {a} et cherche {q}|ferme {a}|cherche {q}|cherche {q} sur {a}|mets de la musique|mets {q}|arrête la musique|chanson suivante|descends la page|fais défiler vers le bas|reviens en arrière|clique sur le premier résultat|clique sur le bouton|ajoute-le au panier|commande {q}|envoie un message à maman|écris bonjour à tous|copie ça|ouvre un nouvel onglet|ferme l'onglet|lis cette page|résume cette page|monte le volume|fais une capture d'écran|traduis ça en anglais|montre-moi le moins cher",
    "de": "öffne {a}|öffne {a} und suche nach {q}|schließ {a}|such nach {q}|suche {q} auf {a}|spiel Musik|spiel {q}|stopp die Musik|nächstes Lied|scroll nach unten|geh zurück|klick auf das erste Ergebnis|klick auf den Button|leg es in den Warenkorb|bestell {q}|schick Mama eine Nachricht|schreib hallo zusammen|kopier das|öffne einen neuen Tab|schließ den Tab|lies diese Seite vor|fass diese Seite zusammen|mach lauter|mach einen Screenshot|übersetz das ins Englische|zeig mir das billigste",
    "pt": "abre o {a}|abra o {a} e procure {q}|feche o {a}|pesquise {q}|procura {q} no {a}|toca uma música|toque {q}|para a música|próxima música|role para baixo|volte|clique no primeiro resultado|clique no botão|coloca no carrinho|peça {q}|manda uma mensagem para a mãe|escreva olá a todos|copie isso|abre uma nova aba|feche a aba|leia esta página|resuma esta página|aumenta o volume|tire um print da tela|traduz isso para inglês|me mostra o mais barato",
    "it": "apri {a}|apri {a} e cerca {q}|chiudi {a}|cerca {q}|cerca {q} su {a}|metti un po' di musica|metti {q}|ferma la musica|prossima canzone|scorri in basso|torna indietro|clicca sul primo risultato|clicca sul pulsante|aggiungilo al carrello|ordina {q}|manda un messaggio a mamma|scrivi ciao a tutti|copia questo|apri una nuova scheda|chiudi la scheda|leggi questa pagina|riassumi questa pagina|alza il volume|fai uno screenshot|traducilo in inglese|mostrami il più economico",
    "nl": "open {a}|open {a} en zoek naar {q}|sluit {a}|zoek {q}|zoek {q} op {a}|speel muziek af|zet {q} op|stop de muziek|volgende nummer|scroll naar beneden|ga terug|klik op het eerste resultaat|klik op de knop|leg het in mijn winkelwagen|bestel {q}|stuur mama een bericht|typ hallo allemaal|kopieer dit|open een nieuw tabblad|sluit het tabblad|lees deze pagina voor|vat deze pagina samen|zet het volume hoger|maak een screenshot|vertaal dit naar het Engels|laat me de goedkoopste zien",
    "pl": "otwórz {a}|otwórz {a} i wyszukaj {q}|zamknij {a}|wyszukaj {q}|włącz muzykę|puść {q}|zatrzymaj muzykę|następna piosenka|przewiń w dół|wróć|kliknij pierwszy wynik|kliknij przycisk|dodaj to do koszyka|zamów {q}|wyślij wiadomość do mamy|napisz cześć wszystkim|skopiuj to|otwórz nową kartę|zamknij kartę|przeczytaj tę stronę|streść tę stronę|podgłośnij|zrób zrzut ekranu|przetłumacz to na angielski|pokaż mi najtańszy",
    "ru": "открой {a}|открой {a} и найди {q}|закрой {a}|найди {q}|включи музыку|включи {q}|останови музыку|следующая песня|прокрути вниз|вернись назад|нажми на первый результат|нажми на кнопку|добавь в корзину|закажи {q}|отправь сообщение маме|напиши всем привет|скопируй это|открой новую вкладку|закрой вкладку|прочитай эту страницу|перескажи эту страницу|сделай громче|сделай скриншот|переведи это на английский|покажи самый дешёвый",
    "tr": "{a} aç|{a}'u aç ve {q} ara|{a} kapat|{q} ara|müzik çal|{q} çal|müziği durdur|sonraki şarkı|aşağı kaydır|geri dön|ilk sonuca tıkla|düğmeye tıkla|sepete ekle|{q} sipariş et|anneme mesaj gönder|herkese merhaba yaz|bunu kopyala|yeni sekme aç|sekmeyi kapat|bu sayfayı oku|bu sayfayı özetle|sesi aç|ekran görüntüsü al|bunu İngilizceye çevir|en ucuzunu göster",
    "ar": "افتح {a}|افتح {a} وابحث عن {q}|أغلق {a}|ابحث عن {q}|شغل موسيقى|شغل {q}|أوقف الموسيقى|الأغنية التالية|انزل لأسفل|ارجع للخلف|اضغط على النتيجة الأولى|اضغط على الزر|أضفه إلى السلة|اطلب {q}|أرسل رسالة إلى أمي|اكتب مرحبا بالجميع|انسخ هذا|افتح علامة تبويب جديدة|أغلق علامة التبويب|اقرأ هذه الصفحة|لخص هذه الصفحة|ارفع الصوت|خذ لقطة شاشة|ترجم هذا إلى الإنجليزية|أرني الأرخص",
    "id": "buka {a}|buka {a} dan cari {q}|tutup {a}|cari {q}|putar musik|putar {q}|hentikan musiknya|lagu berikutnya|gulir ke bawah|kembali|klik hasil pertama|klik tombolnya|masukkan ke keranjang|pesan {q}|kirim pesan ke ibu|ketik halo semuanya|salin ini|buka tab baru|tutup tabnya|bacakan halaman ini|ringkas halaman ini|keraskan volumenya|ambil tangkapan layar|terjemahkan ini ke bahasa Inggris|tunjukkan yang paling murah",
    "vi": "mở {a}|mở {a} và tìm {q}|đóng {a}|tìm {q}|bật nhạc|phát {q}|tắt nhạc|bài tiếp theo|cuộn xuống|quay lại|nhấp vào kết quả đầu tiên|bấm vào nút đó|thêm vào giỏ hàng|đặt {q}|nhắn tin cho mẹ|gõ xin chào mọi người|sao chép cái này|mở tab mới|đóng tab|đọc trang này|tóm tắt trang này|tăng âm lượng|chụp màn hình|dịch cái này sang tiếng Anh|cho tôi xem cái rẻ nhất",
    "ja": "{a}を開いて|{a}を開いて{q}を検索して|{a}を閉じて|{q}を検索して|音楽をかけて|{q}を再生して|音楽を止めて|次の曲|下にスクロールして|戻って|最初の結果をクリックして|ボタンを押して|カートに入れて|{q}を注文して|お母さんにメッセージを送って|みなさんこんにちはと入力して|これをコピーして|新しいタブを開いて|タブを閉じて|このページを読んで|このページを要約して|音量を上げて|スクリーンショットを撮って|これを英語に翻訳して|一番安いのを見せて",
    "ko": "{a} 열어줘|{a} 열고 {q} 검색해줘|{a} 닫아줘|{q} 검색해줘|음악 틀어줘|{q} 재생해줘|음악 꺼줘|다음 노래|아래로 스크롤해줘|뒤로 가|첫 번째 결과를 클릭해|버튼을 눌러줘|장바구니에 담아줘|{q} 주문해줘|엄마한테 메시지 보내줘|안녕하세요라고 입력해줘|이거 복사해줘|새 탭 열어줘|탭 닫아줘|이 페이지 읽어줘|이 페이지 요약해줘|볼륨 올려줘|스크린샷 찍어줘|이걸 영어로 번역해줘|제일 싼 거 보여줘",
    "zh": "打开{a}|打开{a}搜索{q}|关闭{a}|搜索{q}|播放音乐|播放{q}|停止播放|下一首|向下滚动|返回|点击第一个结果|点一下按钮|加入购物车|订一份{q}|给妈妈发消息|输入大家好|复制这个|打开新标签页|关闭标签页|读一下这个页面|总结一下这个页面|把音量调大|截个图|把这个翻译成英文|给我看最便宜的|打開{a}|搜尋{q}|播放下一首歌|加到購物車|往下捲",
}
QUERIES = "pizza|jazz|iPhone|headphones|Paris|running shoes|Taylor Swift|biryani|football|coffee|lofi|laptop|sushi|cricket score".split("|")
names = [a for a in (WORDS["app"] + "|" + WORDS["site"]).split("|") if not a.startswith(("the ", "my "))]

lines, seen = [], set()
apart = {"meetings": [], "hindi-talk": [], "hindi-requests": []}


def add(label, weight, text):
    key = plain(text)
    if key and key not in seen and key not in leave_out:
        seen.add(key)
        lines.append((label, weight, text.replace("\t", " ")))


# What people say word for word like this counts more than one of thousands of mixed ones.
for text in MORE:
    if "{" not in text:
        add(2, 60, text)
for _ in range(90_000):
    text = follow()
    add(2, 8, digits(text) if random.random() < 0.5 else text)
for text in goes_on:
    if "{" not in text:
        add(2, 60, text)
for _ in range(120_000):
    add(2, 8, goes())
for _ in range(240_000):
    text = request()
    add(1, 3, digits(text) if random.random() < 0.5 else text)
for _ in range(60_000):
    add(0, 2, small_talk())
# Something for another time: the time in front or behind. People also tell each other when things happen.
for _ in range(40_000):
    when, text = spell(random.choice(LATER)), random.choice([one, action])()
    text = random.choice([f"{when} {text}", f"{when} {text}", f"{text} {when}", f"remember to {text} {when}", f"{when} do this again", f"do that {when}", f"remind me {when} to {text}"])
    add(1, 3, digits(text) if random.random() < 0.5 else text)
for _ in range(15_000):
    when, text = spell(random.choice(LATER)), fill(random.choice(TOLD))
    text = random.choice([f"{when} {text}", f"{text} {when}"])
    add(0, 4, digits(text) if random.random() < 0.5 else text)
for _ in range(4_000):
    when, name = spell(random.choice(BAAD)), random.choice(names)
    add(1, 3, when + " " + fill(random.choice(BHEJ).replace("{a}", name)))
    add(0, 4, when + " " + random.choice(HOGA))
for variants in OTHERS.values():
    for v in variants.split("|"):
        for _ in range(40 if "{" in v else 1):
            add(1, 3, v.replace("{a}", random.choice(names)).replace("{q}", random.choice(QUERIES)))
with tarfile.open(fetch(MASSIVE, "massive.tgz")) as tar:
    for member in tar:
        if member.name.endswith(".jsonl"):
            english, hindi = "en-US" in member.name, "hi-IN" in member.name
            for l in tar.extractfile(member):
                r = json.loads(l)
                # The names of other assistants and greetings say nothing about the request.
                text = re.sub(r"(?i)^((hey|hi|okay|ok|olly|alexa|siri|google|please)\b[ ,]*)+", "", r["utt"])
                if r["partition"] == "test":
                    if hindi:
                        apart["hindi-requests"].append(latin(text))
                    continue
                add(1, 3 if english else 1, text)
                if english:
                    add(1, 3, digits(text))
                if hindi:
                    add(1, 3, latin(text))

# Meetings: every voice has its own file with the time of each word.
said = collections.defaultdict(list)
for name, url in MEETINGS.items():
    with zipfile.ZipFile(fetch(url, name)) as meetings:
        for voice in sorted(n for n in meetings.namelist() if re.search(r"(?i)(^|/)words/[^/]+\.words\.xml$", n)):
            sentence, last, room = [], None, voice.split("/")[-1].split(".")[0]
            for m in re.finditer(r"<w ([^>]*)>([^<]*)</w>", meetings.read(voice).decode("latin-1")):
                about, word = dict(re.findall(r'(\w+)="([^"]*)"', m[1])), html.unescape(m[2]).strip().replace("_", "")
                if not any(c.isalnum() for c in word):
                    continue
                start, end = (float(about.get(k) or last or 0) for k in ("starttime", "endtime"))
                if last is not None and start - last > 0.7 and sentence:
                    said[room].append(" ".join(sentence))
                    sentence = []
                sentence.append(word)
                last = end
            said[room].append(" ".join(sentence))
rooms = sorted(said)
held = set(random.Random(5).sample(rooms, len(rooms) // 4))
apart["meetings"] = [t for r in rooms if r in held for t in said[r] if t]
for text, times in collections.Counter(t for r in rooms if r not in held for t in said[r]).items():
    # "Yeah, I think so" is heard more often than any other sentence.
    add(0, 3 + round(math.log2(times)), digits(text) if random.random() < 0.5 else text)

for language in LANGUAGES:
    with bz2.open(fetch(TATOEBA.format(language), language + ".bz2"), "rt", encoding="utf-8") as f:
        talk = [l.rstrip("\n").split("\t")[-1] for l in f]
    random.shuffle(talk)
    for text in talk[: 420_000 if language == "eng" else 14_000]:
        if language == "eng" and random.random() < 0.5:
            text = digits(text)
        add(0, 1, text)
        if language == "hin":
            if random.random() < 0.05:
                apart["hindi-talk"].append(latin(text))
            else:
                add(0, 3, latin(text))
                words = latin(text).split()
                if len(words) > 4:
                    start = random.randrange(len(words) - 2)
                    add(0, 2, " ".join(words[start : start + random.randint(2, 6)]))
        words = text.split()
        # A microphone also hears halves of sentences and single words.
        if len(words) > 4 and random.random() < 0.35:
            start = random.randrange(len(words) - 2)
            add(0, 1, " ".join(words[start : start + random.randint(2, 6)]))
        elif random.random() < 0.15:
            add(0, 1, random.choice(words))
random.shuffle(lines)
with open(out, "w", encoding="utf-8") as f:
    f.writelines(f"{a}\t{w}\t{t}\n" for a, w, t in lines)
for name, sentences in apart.items():
    with open(os.path.join(folder, name + ".txt"), "w", encoding="utf-8") as f:
        f.write("\n".join(sentences) + "\n")
print({name: sum(a == k for a, _, _ in lines) for k, name in enumerate(["talk", "requests", "follow-ups"])})

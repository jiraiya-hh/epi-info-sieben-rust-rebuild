//! Words for a password that is written on paper and read back by somebody
//! else: short, common, and hard to confuse. Five of 512 are 45 bits, and
//! each guess takes half a second.

const WORDS: &str = "
able acid actor adult agent alarm album angle animal ankle apple apron
arch arm army arrow artist atlas aunt autumn baby bacon badge baker
ball bamboo banana band bank barber barn basket bath battery beach bean
bear beard bed beetle bell belt bench bicycle bird biscuit black blanket
blue board boat body bone book boot border bottle bowl box boy
bracelet brain branch bread brick bridge broom brother brown brush bucket buffalo
building bullet bus butter button cabbage cabin cable cactus cage cake calendar
camel camera camp canal candle canoe captain car card carpet carrot castle
cat cattle cave ceiling chain chair chalk cheese cherry chest chicken child
chimney church circle city clay clean clock cloth cloud clown coal coast
coat coconut coffee coin collar comb compass cook copper coral corn corner
cotton couch cousin cow crab crane crayon cricket crocodile crow crown cup
curtain cushion dance daughter deer dentist desert desk diamond dinner doctor dog
doll dolphin donkey door dragon drawer dream dress driver drum duck eagle
ear earth east egg eight elbow elephant eleven engine evening eye face
factory family farmer father feather fence ferry field finger fire fish flag
flame floor flour flower flute fog food foot forest fork fox frame
friend frog fruit garage garden garlic gate ginger giraffe girl glass glove
goat gold goose grandma grape grass green guitar hair hammer hand harbor
hat hawk head heart helmet hen hill hippo history holiday honey hook
horn horse hospital hotel house hundred ice iron island jacket jar jeep
jelly jewel judge juice jungle kettle key king kitchen kite kitten knee
knife ladder lake lamp land lantern leaf leather leg lemon leopard letter
library light lime lion lizard lobster lock lunch machine magnet mango map
marble market mask mattress meadow melon metal milk mill mirror monkey moon
morning mother motor mountain mouse mouth museum music nail neck needle nest
net night nine north nose notebook number nurse ocean office olive onion
orange orchid oven owl paddle page paint palace palm pan panda papaya
paper park parrot party path peach peacock peanut pear pen pencil pepper
petal phone photo piano picnic pig pigeon pillow pilot pine pink pipe
planet plate plum pocket police pond pony potato prince pumpkin purple purse
queen rabbit radio railway rain rainbow red ribbon rice ring river road
robot rock roof room rope rose round ruler sail salad salt sand
sandal school scissors sea seed seven shark sheep shelf shell ship shirt
shoe shop shoulder shovel silk silver singer sister six skin sky sleep
smoke snail snake snow soap sock soil soldier song soup south space
spider spoon spring square squirrel stairs star station statue steam stone storm
stove student sugar suitcase summer sun swan table tailor tea teacher
temple ten tent thread three thumb ticket tiger tile toast tomato tooth
towel tower town toy tractor train tree triangle truck trumpet tunnel turtle
umbrella uncle valley vase village violin wagon wall wallet walnut watch
water wave west whale wheat wheel whistle white wind window wing winter
wolf wood wool yellow zebra anchor basil clover ladle magpie";

fn list() -> Vec<&'static str> {
	WORDS.split_whitespace().take(512).collect()
}

/// Five words by chance.
pub(super) fn five() -> Result<String, String> {
	let mut bytes = [0u8; 10];
	getrandom::fill(&mut bytes).map_err(|e| format!("No random numbers: {e}"))?;
	let words = list();
	let pick = |b: &[u8]| words[usize::from(u16::from_be_bytes([b[0], b[1]])) % words.len()];
	Ok(bytes.chunks(2).map(pick).collect::<Vec<_>>().join(" "))
}

#[test]
fn there_are_512_different_words() {
	let words = list();
	let different: std::collections::BTreeSet<_> = words.iter().collect();
	let mut seen = std::collections::BTreeSet::new();
	let twice: Vec<_> = words.iter().filter(|w| !seen.insert(**w)).collect();
	assert_eq!((words.len(), different.len()), (512, 512), "{twice:?}");
	assert_eq!(five().unwrap().split(' ').count(), 5);
	assert_ne!(five().unwrap(), five().unwrap());
}

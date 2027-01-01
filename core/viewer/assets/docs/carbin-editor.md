# Carbin Editor

A `.carbin` lists the models of a car: which part each one belongs to, where it lies, and how it behaves in rain, dirt and crashes.

## Opening

Open a `.carbin` or a car ZIP. Several files can be open next to each other.

## Auto Carbin

Fills a carbin from the modelbins of a car, so you do not have to enter them one by one.

1. Click **Auto Carbin** and choose the car folder or its ZIP.
2. Choose the carbin to fill, or make a new one for a game.
3. Look at the result, then **Open in the editor** and **Save**.

What it does:

- New models are added. A model with the same name but another last letter, such as `hood_a` and `hood_b`, shows where the new one belongs and passes on its bone, draw groups and weather flags.
- Without such a model, the part comes from the file name: `bumperF`, `bumperR`, `hood`, `skirt`, `wing`, `exhaust`, `engine` and so on. Everything else goes to the car body.
- Lists of materials and wrong paths are corrected. Other settings of known models stay.
- Models that are not among your files stay, because they may lie in the game. They are listed.

Starting from the carbin of the original car is safer than a new one: a new carbin knows no upgrades, bones or drop parts. It has not been tested in a game yet.

**Projects** do the same by themselves at every build.

## Parts and models

- **Standard parts** belong to the car, **Upgradable parts** depend on the tuning. Each upgrade has its own models.
- Add, duplicate, move, sort and remove models. **Add** also copies a model from another car.
- **Levels of detail** and **draw groups** decide when a model is drawn.
- **Weather and damage** switches snow, dirt, wetness, damage and scratches. **Set all like FH6** uses the values of original cars.

## Upgrade IDs, the easy way

An upgrade ID is the number of one entry in the upgrade shop, for example the second front bumper. The game shows a model only with the upgrades whose IDs it has.

1. Open **Upgrades** and choose the part, such as FrontBumper.
2. Choose your model. Below it, **Shown with these upgrades** lists every entry of the shop: Stock, Level 3 and so on, each with its ID.
3. Tick the ones your model belongs to. That is all; no number has to be typed.

A click on an ID copies it. The list of models says for each one what it is shown with. **Never shown** or **No such upgrade** in red means a mistake.

**Where do the IDs come from?** Open the decrypted database of the game once, here or in the Car Editor. Then **Upgrade IDs of the game** lists all entries this car has in the game, and **Add the missing** puts them into the carbin. Without a database: the numbers start with the number of the car, and stock is mostly that number followed by 000.

**A new part besides those of the game** needs a place in the shop: in the Car Editor, open Body parts and press +. The new ID is shown there at once.

## Saving for another game

Choose the game under **Configuration**. The carbin is converted when it is saved; the models inside need the **Conversion Tool**.

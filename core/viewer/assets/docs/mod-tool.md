# Forza Mod Tool

Changes the car database, saves and animations. Based on Forza Mod Tool by HTTPJXRDN. The files must be decrypted.

## Car Editor

Prices, engine swaps, power, tires, rims, suspension and widebody kits of a `gamedb.slt`. Pictures of the cars come from the game folder. A change can be shared as a file and used in another database.

## DB Browser

All tables of the database, with search, filters, sorting and SQL. Works with FH2, FH5 and FH6.

## Merge Database

After a game update: compares the new database, your changed one and, if you have it, the old original. It takes your changes over and shows where both changed the same value. The other tabs merge whole game files and widebody kits.

## Save Editor

Credits, wheelspins, skill points, progress, settings and the garage of a decrypted FH6 save, or an FH2 save of Azimuth. Keep a copy: a wrong value can make a save unreadable, and changed values can lead to a ban online.

## Animation Swap

Takes door, hood, wing and suspension animations from another car. You choose the ZIP or `.clipd` of the donor yourself. Skeletons can be written as JSON and read back.

## Good to know

- Tracks of Motorsport whose files point to a shared store (`Dedupe`) cannot be extracted completely.
- Pictures of FH2 cars are not shown.

## Pictures in the garage

The garage of the Save Editor shows a picture of each car from the game folder. **Photos** takes the folder `CacheThumbnails` of the game and shows the photos of your own cars instead.

## Rebuilt cars

**Get cars** in the Car Editor also reads files that hold one rebuilt car for Forza Horizon 6. The car takes the place of the one with the same number and name; lists the game shares stay as they are.

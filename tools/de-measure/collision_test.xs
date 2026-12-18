// collision_test.xs: measures how AoE2 DE resolves contact between units.
//
// Run it in a blank scenario (see README.md). It builds every test itself,
// on its own patch of map, gives the orders, and records every test unit's
// position, hit points and target each tick to <scenario name>.xsdat in the
// profile folder. The game shows "collision_test: done" in chat when it ends.
//
// Players: 1 and 2 are enemies. Gaia owns animals, trees and the gold mine.
// Nothing in the scenario itself is needed beyond an empty grass map of at
// least 144 x 144 tiles (Medium or larger).
//
// File format, all little-endian 32-bit values written with xsWriteInt and
// xsWriteFloat:
//   header:   int 0x434F4C31 ("COL1"), int version 1
//   unit:     int 1, int test, int unitId, int objectId, int player
//   type:     int 2, int objectId, float sizeX, float sizeY, float obstruction,
//             float friendlyScale, float speed
//   sample:   int 3, int timeMs, int unitId, float x, float y, float hp,
//             int targetId, float actionId
//   order:    int 4, int timeMs, int test, int step
//   end:      int 9, int timeMs

// ---- DE object ids (from DE's .dat) ----
const int cObjVillager = 83;
const int cObjMilitia = 74;
const int cObjSpearman = 93;
const int cObjArcher = 4;
const int cObjKnight = 38;
const int cObjScout = 448;
const int cObjRam = 35;
const int cObjMangonel = 280;
const int cObjSheep = 594;
const int cObjDeer = 65;
const int cObjGoldMine = 66;
const int cObjOakTree = 349;

const int cMaxUnits = 400;
const int cEndMs = 120000;

int gUnits = -1;     // tracked unit ids
int gUnitCount = 0;
int gOrder = -1;     // one-element array for single-unit orders
int gStep = 0;       // which scheduled step runs next
bool gDone = false;

// Test numbers, written with each unit and order.
const int cTestOverlap = 1;        // units created on top of each other
const int cTestOwnIdle = 2;        // walk through an own idle unit
const int cTestEnemyIdle = 3;      // walk through an enemy idle unit
const int cTestHeadOn = 4;         // two units walk head-on, open and in a gap
const int cTestCrowdOwn = 5;       // 20 own units each sent to one point
const int cTestCrowdMixed = 6;     // 10 own and 10 enemy villagers to one point
const int cTestMelee = 7;          // 10 militia attack one ram
const int cTestWork = 8;           // 8 villagers on a tree, a mine, a sheep
const int cTestAnimals = 9;        // a villager walks through a sheep and a deer
const int cTestFireInCrowd = 10;   // archers crowded next to an enemy in range

// Int to float, so no expression mixes the two.
float f(int v) {
   float r = v;
   return (r);
}

vector at(float x, float y) {
   return (xsVectorSet(x, y, 0.0));
}

int spawn(int test, int objectId, int player, float x, float y) {
   int id = xsCreateUnit(objectId, player, at(x, y), false, false, false);
   if (id >= 0 && gUnitCount < cMaxUnits) {
      xsArraySetInt(gUnits, gUnitCount, id);
      gUnitCount = gUnitCount + 1;
      xsWriteInt(1);
      xsWriteInt(test);
      xsWriteInt(id);
      xsWriteInt(objectId);
      xsWriteInt(player);
   }
   return (id);
}

void noAttack(int unitId) {
   xsSetUnitProperty(unitId, cUnitStance, cStanceNoAttack, 0);
}

void order(int test, int unitId, int action, float x, float y, int targetId) {
   xsArraySetInt(gOrder, 0, unitId);
   xsTaskUnits(gOrder, action, at(x, y), targetId, false, false, false, -1);
}

void mark(int test, int step) {
   xsWriteInt(4);
   xsWriteInt(xsGetTime());
   xsWriteInt(test);
   xsWriteInt(step);
}

void writeType(int objectId) {
   xsWriteInt(2);
   xsWriteInt(objectId);
   xsWriteFloat(xsGetObjectAttribute(1, objectId, cUnitSizeX, 0));
   xsWriteFloat(xsGetObjectAttribute(1, objectId, cUnitSizeY, 0));
   xsWriteFloat(xsGetObjectAttribute(1, objectId, cObstructionType, 0));
   xsWriteFloat(xsGetObjectAttribute(1, objectId, cMinSizeMultiplier, 0));
   xsWriteFloat(xsGetObjectAttribute(1, objectId, cMovementSpeed, 0));
}

// Each test has its own 30 x 30 tile patch; patch k is centred here.
float px(int k) { return (20.0 + 30.0 * f(k % 4)); }
float py(int k) { return (20.0 + 30.0 * f(k / 4)); }

// Unit ids each test needs again for its orders.
int gIds = -1;
int ids(int slot) { return (xsArrayGetInt(gIds, slot)); }
void keep(int slot, int id) { xsArraySetInt(gIds, slot, id); }

void setup() {
   int i = 0;
   int kind = 0;
   int obj = 0;
   int n = 0;
   float cx = 0.0;
   float cy = 0.0;

   // 1. Overlap: pairs of the same unit on one spot, and a villager on a militia.
   cx = px(0);
   cy = py(0);
   spawn(cTestOverlap, cObjVillager, 1, cx - 6.0, cy - 6.0);
   spawn(cTestOverlap, cObjVillager, 1, cx - 6.0, cy - 6.0);
   spawn(cTestOverlap, cObjMilitia, 1, cx, cy - 6.0);
   spawn(cTestOverlap, cObjMilitia, 1, cx, cy - 6.0);
   spawn(cTestOverlap, cObjArcher, 1, cx + 6.0, cy - 6.0);
   spawn(cTestOverlap, cObjArcher, 1, cx + 6.0, cy - 6.0);
   spawn(cTestOverlap, cObjKnight, 1, cx - 6.0, cy);
   spawn(cTestOverlap, cObjKnight, 1, cx - 6.0, cy);
   spawn(cTestOverlap, cObjVillager, 1, cx, cy);
   spawn(cTestOverlap, cObjMilitia, 1, cx, cy);
   spawn(cTestOverlap, cObjVillager, 1, cx + 6.0, cy);
   spawn(cTestOverlap, cObjVillager, 2, cx + 6.0, cy);   // own and enemy on one spot
   i = 0;
   while (i < gUnitCount) {
      noAttack(xsArrayGetInt(gUnits, i));
      i = i + 1;
   }

   // 2. Own idle unit in the way: walker starts 5 tiles west, target 5 tiles east.
   //    Rows: villager/villager, militia/villager, knight/archer, archer/archer,
   //    villager/militia.
   cx = px(1);
   cy = py(1);
   keep(0, spawn(cTestOwnIdle, cObjVillager, 1, cx - 5.0, cy - 8.0));
   spawn(cTestOwnIdle, cObjVillager, 1, cx, cy - 8.0);
   keep(1, spawn(cTestOwnIdle, cObjMilitia, 1, cx - 5.0, cy - 4.0));
   spawn(cTestOwnIdle, cObjVillager, 1, cx, cy - 4.0);
   keep(2, spawn(cTestOwnIdle, cObjKnight, 1, cx - 5.0, cy));
   spawn(cTestOwnIdle, cObjArcher, 1, cx, cy);
   keep(3, spawn(cTestOwnIdle, cObjArcher, 1, cx - 5.0, cy + 4.0));
   spawn(cTestOwnIdle, cObjArcher, 1, cx, cy + 4.0);
   keep(4, spawn(cTestOwnIdle, cObjVillager, 1, cx - 5.0, cy + 8.0));
   spawn(cTestOwnIdle, cObjMilitia, 1, cx, cy + 8.0);

   // 3. Enemy idle unit in the way: the same rows against player 2. Everyone is
   //    on no-attack so nobody fights.
   cx = px(2);
   cy = py(2);
   keep(5, spawn(cTestEnemyIdle, cObjVillager, 1, cx - 5.0, cy - 8.0));
   noAttack(spawn(cTestEnemyIdle, cObjVillager, 2, cx, cy - 8.0));
   keep(6, spawn(cTestEnemyIdle, cObjMilitia, 1, cx - 5.0, cy - 4.0));
   noAttack(spawn(cTestEnemyIdle, cObjVillager, 2, cx, cy - 4.0));
   keep(7, spawn(cTestEnemyIdle, cObjKnight, 1, cx - 5.0, cy));
   noAttack(spawn(cTestEnemyIdle, cObjArcher, 2, cx, cy));
   keep(8, spawn(cTestEnemyIdle, cObjArcher, 1, cx - 5.0, cy + 4.0));
   noAttack(spawn(cTestEnemyIdle, cObjArcher, 2, cx, cy + 4.0));
   keep(9, spawn(cTestEnemyIdle, cObjVillager, 1, cx - 5.0, cy + 8.0));
   noAttack(spawn(cTestEnemyIdle, cObjMilitia, 2, cx, cy + 8.0));
   i = 5;
   while (i <= 9) {
      noAttack(ids(i));
      i = i + 1;
   }

   // 4. Head-on: two militia in the open, two villagers through a one-tile gap
   //    in a wall of trees running north-south.
   cx = px(3);
   cy = py(3);
   keep(10, spawn(cTestHeadOn, cObjMilitia, 1, cx - 6.0, cy - 6.0));
   keep(11, spawn(cTestHeadOn, cObjMilitia, 1, cx + 6.0, cy - 6.0));
   i = -6;
   while (i <= 10) {
      if (i != 4) {
         xsCreateUnit(cObjOakTree, 0, at(cx + 0.5, cy + f(i) + 0.5), false, false, false);
      }
      i = i + 1;
   }
   keep(12, spawn(cTestHeadOn, cObjVillager, 1, cx - 6.0, cy + 4.5));
   keep(13, spawn(cTestHeadOn, cObjVillager, 1, cx + 6.0, cy + 4.5));

   // 5. Crowd of own units, four kinds, 20 each in a 5 x 4 block.
   //    Patches 4 to 7; slots 20 + 20 * kind + n.
   while (kind < 4) {
      if (kind == 0) { obj = cObjVillager; }
      if (kind == 1) { obj = cObjMilitia; }
      if (kind == 2) { obj = cObjArcher; }
      if (kind == 3) { obj = cObjKnight; }
      cx = px(4 + kind);
      cy = py(4 + kind);
      n = 0;
      while (n < 20) {
         keep(20 + 20 * kind + n, spawn(cTestCrowdOwn, obj, 1, cx - 8.0 + 1.5 * f(n % 5), cy - 3.0 + 1.5 * f(n / 5)));
         n = n + 1;
      }
      kind = kind + 1;
   }

   // 6. Mixed crowd: 10 villagers of each player, enemies on no-attack.
   cx = px(8);
   cy = py(8);
   n = 0;
   while (n < 10) {
      keep(100 + n, spawn(cTestCrowdMixed, cObjVillager, 1, cx - 8.0, cy - 7.0 + 1.5 * f(n)));
      keep(110 + n, spawn(cTestCrowdMixed, cObjVillager, 2, cx + 8.0, cy - 7.0 + 1.5 * f(n)));
      noAttack(ids(100 + n));
      noAttack(ids(110 + n));
      n = n + 1;
   }

   // 7. Melee crowd: 10 militia attack one ram with raised hit points.
   cx = px(9);
   cy = py(9);
   xsEffectAmount(cSetAttribute, cObjRam, cHitpoints, 3000.0, 2, -1);
   keep(120, spawn(cTestMelee, cObjRam, 2, cx + 4.0, cy));
   n = 0;
   while (n < 10) {
      keep(121 + n, spawn(cTestMelee, cObjMilitia, 1, cx - 6.0, cy - 4.5 + f(n)));
      n = n + 1;
   }

   // 8. Work spots: 8 villagers each on a tree, a gold mine and an own sheep.
   cx = px(10);
   cy = py(10);
   keep(140, xsCreateUnit(cObjOakTree, 0, at(cx - 6.0, cy), false, false, false));
   keep(141, xsCreateUnit(cObjGoldMine, 0, at(cx, cy), false, false, false));
   keep(142, spawn(cTestWork, cObjSheep, 1, cx + 6.0, cy));
   n = 0;
   while (n < 24) {
      keep(150 + n, spawn(cTestWork, cObjVillager, 1, cx - 7.0 + 0.6 * f(n), cy - 6.0));
      n = n + 1;
   }

   // 9. Animals: a villager walks through a gaia sheep, another through a deer.
   cx = px(11);
   cy = py(11);
   spawn(cTestAnimals, cObjSheep, 0, cx, cy - 4.0);
   spawn(cTestAnimals, cObjDeer, 0, cx, cy + 4.0);
   keep(180, spawn(cTestAnimals, cObjVillager, 1, cx - 6.0, cy - 4.0));
   keep(181, spawn(cTestAnimals, cObjVillager, 1, cx - 6.0, cy + 4.0));

   // 10. Fire in a crowd: 12 archers sent to one point 4 tiles from an enemy ram.
   cx = px(12);
   cy = py(12);
   keep(190, spawn(cTestFireInCrowd, cObjRam, 2, cx + 4.0, cy));
   n = 0;
   while (n < 12) {
      keep(191 + n, spawn(cTestFireInCrowd, cObjArcher, 1, cx - 8.0 + 1.5 * f(n % 4), cy - 3.0 + 1.5 * f(n / 4)));
      noAttack(ids(191 + n));
      n = n + 1;
   }
}

// The orders, by time after the start.
void runSteps(int t) {
   int i = 0;
   int k = 0;
   float cx = 0.0;
   float cy = 0.0;

   if (gStep == 0 && t >= 3000) {
      // Tests 2 and 3: every walker goes 10 tiles east through its idle unit.
      i = 0;
      while (i <= 4) {
         order(cTestOwnIdle, ids(i), cActionTypeMove, px(1) + 5.0, py(1) - 8.0 + 4.0 * f(i), -1);
         order(cTestEnemyIdle, ids(5 + i), cActionTypeMove, px(2) + 5.0, py(2) - 8.0 + 4.0 * f(i), -1);
         i = i + 1;
      }
      mark(cTestOwnIdle, 1);
      mark(cTestEnemyIdle, 1);
      // Test 4: head-on.
      order(cTestHeadOn, ids(10), cActionTypeMove, px(3) + 6.0, py(3) - 6.0, -1);
      order(cTestHeadOn, ids(11), cActionTypeMove, px(3) - 6.0, py(3) - 6.0, -1);
      order(cTestHeadOn, ids(12), cActionTypeMove, px(3) + 6.0, py(3) + 4.5, -1);
      order(cTestHeadOn, ids(13), cActionTypeMove, px(3) - 6.0, py(3) + 4.5, -1);
      mark(cTestHeadOn, 1);
      // Test 9: villagers walk through the animals.
      order(cTestAnimals, ids(180), cActionTypeMove, px(11) + 6.0, py(11) - 4.0, -1);
      order(cTestAnimals, ids(181), cActionTypeMove, px(11) + 6.0, py(11) + 4.0, -1);
      mark(cTestAnimals, 1);
      gStep = 1;
   }
   if (gStep == 1 && t >= 4000) {
      // Test 5: every unit sent on its own to the patch centre (no formation).
      k = 0;
      while (k < 4) {
         i = 0;
         while (i < 20) {
            order(cTestCrowdOwn, ids(20 + 20 * k + i), cActionTypeMove, px(4 + k) + 4.0, py(4 + k), -1);
            i = i + 1;
         }
         k = k + 1;
      }
      mark(cTestCrowdOwn, 1);
      // Test 6: both players' villagers to the same point.
      i = 0;
      while (i < 20) {
         order(cTestCrowdMixed, ids(100 + i), cActionTypeMove, px(8), py(8), -1);
         i = i + 1;
      }
      mark(cTestCrowdMixed, 1);
      // Test 7: militia attack the ram.
      i = 0;
      while (i < 10) {
         order(cTestMelee, ids(121 + i), cActionTypeDefault, px(9) + 4.0, py(9), ids(120));
         i = i + 1;
      }
      mark(cTestMelee, 1);
      // Test 8: 8 villagers on each resource.
      i = 0;
      while (i < 24) {
         order(cTestWork, ids(150 + i), cActionTypeDefault, 0.0, 0.0, ids(140 + i / 8));
         i = i + 1;
      }
      mark(cTestWork, 1);
      // Test 10: archers crowd one point, out of range at first (no-attack on).
      i = 0;
      while (i < 12) {
         order(cTestFireInCrowd, ids(191 + i), cActionTypeMove, px(12) - 1.0, py(12), -1);
         i = i + 1;
      }
      mark(cTestFireInCrowd, 1);
      gStep = 2;
   }
   if (gStep == 2 && t >= 30000) {
      // Test 10: archers allowed to fire while still crowded; the ram is in range.
      i = 0;
      while (i < 12) {
         xsSetUnitProperty(ids(191 + i), cUnitStance, cStanceStandGround, 0);
         i = i + 1;
      }
      mark(cTestFireInCrowd, 2);
      gStep = 3;
   }
}

void sample(int t) {
   int i = 0;
   int id = -1;
   vector p = xsVectorSet(-1.0, -1.0, -1.0);
   while (i < gUnitCount) {
      id = xsArrayGetInt(gUnits, i);
      if (xsDoesUnitExist(id)) {
         p = xsGetUnitPosition(id);
         xsWriteInt(3);
         xsWriteInt(t);
         xsWriteInt(id);
         xsWriteFloat(xsVectorGetX(p));
         xsWriteFloat(xsVectorGetY(p));
         xsWriteFloat(xsGetUnitHitpoints(id));
         xsWriteInt(xsGetUnitTargetUnitId(id));
         xsWriteFloat(xsGetUnitProperty(id, cUnitActionId, 0));
      }
      i = i + 1;
   }
}

void main() {
   gUnits = xsArrayCreateInt(cMaxUnits, -1, "collisionUnits");
   gOrder = xsArrayCreateInt(1, -1, "collisionOrder");
   gIds = xsArrayCreateInt(256, -1, "collisionIds");
   xsCreateFile(false);
   xsWriteInt(1129270321);   // 0x434F4C31, "COL1"
   xsWriteInt(1);
   writeType(cObjVillager);
   writeType(cObjMilitia);
   writeType(cObjSpearman);
   writeType(cObjArcher);
   writeType(cObjKnight);
   writeType(cObjScout);
   writeType(cObjRam);
   writeType(cObjMangonel);
   writeType(cObjSheep);
   writeType(cObjDeer);
   setup();
   xsChatData("collision_test: running, wait for done (about 2 minutes of game time)");
}

rule collisionRecord
active
highFrequency
{
   int t = xsGetTime();
   if (gDone) {
      return;
   }
   runSteps(t);
   sample(t);
   if (t >= cEndMs) {
      xsWriteInt(9);
      xsWriteInt(t);
      xsCloseFile();
      gDone = true;
      xsChatData("collision_test: done");
      xsDisableSelf();
   }
}

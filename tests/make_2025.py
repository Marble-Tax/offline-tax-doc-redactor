"""Official blank forms for tax year 2025, filled with invented people.

usage: make_2025.py <dir with blanks> <out dir>     Needs: pip install pypdf cryptography

Blanks come from irs.gov/pub/irs-prior/<form>--2025.pdf and the CRA forms
site. Forms without a 2025 edition use the one in force that year: 1099-INT,
-DIV, -G and -K (2024), 8879 (January 2021) and T5013 (2021).
"""
import json, pathlib, sys
from fillpdf import fill

src, out = map(pathlib.Path, sys.argv[1:3]); out.mkdir(parents=True, exist_ok=True)

def make(form, values, hide, keep, pages=None, name=None):
    name = name or form
    fill(src / f"{form}.pdf", out / f"{name}.pdf", values, pages)
    (out / f"{name}.truth.json").write_text(json.dumps({"hide": hide, "keep": keep}, indent=1, ensure_ascii=False))

P = lambda page, stem, d: {(page, f"{stem}{k}"): v for k, v in d.items()}
# Information returns: the IRS copy and a recipient/state copy, same values.
def both(form, d, hide, keep, pad=""):
    k = lambda n: f"{n:02}" if pad else n
    make(form, {**P(1, "f1_", {k(n): v for n, v in d.items()}), **P(2, "f2_", {k(n): v for n, v in d.items()})}, hide, keep, [1, 2])

make("f1040", {**P(0, "f1_", {14: "Marisol T", 15: "Echeverria", 16: "418662093", 17: "Anders", 18: "Holmqvist", 19: "529417730",
        20: "3317 Saltgrass Way", 21: "22C", 22: "Corpus Christi", 23: "TX", 24: "78411",
        31: "Lucia", 32: "Mateo", 33: "Freya", 35: "Echeverria", 36: "Echeverria", 37: "Holmqvist", 39: "601338274", 40: "601338275", 41: "601338276", 43: "Daughter", 44: "Son", 45: "Parent", 47: "88,214"}),
    **P(1, "f2_", {32: "314074269", 33: "7720418836", 35: "1,204", 37: "Beatrix Nakamura", 38: "361-555-0188", 40: "Architect", 42: "Nurse", 44: "361-555-0171", 45: "marisol.e@example.com",
        46: "Gordon Pettibone", 47: "P02217745", 48: "Pettibone & Lark CPAs", 49: "361-555-0120", 50: "12 Shoreline Blvd, Corpus Christi, TX 78401", 51: "743310928"})},
    ["Marisol", "Echeverria", "Anders", "Holmqvist", "3317 Saltgrass Way", "22C", "Corpus Christi", "78411", "Lucia", "Mateo", "Freya", "601338274", "601338275", "601338276",
     "4 1 8 6 6 2 0 9 3", "418662093", "529417730", "7720418836", "314074269", "Beatrix", "Nakamura", "361-555-0188", "361-555-0171", "marisol.e@example.com", "Gordon", "Pettibone", "P02217745", "361-555-0120", "12 Shoreline Blvd", "743310928"],
    ["Daughter", "Parent", "88,214", "1,204", "Architect", "Nurse", "TX", "Filing Status", "Dependents", "Firm", "Routing number"])
make("f1040sc", P(0, "f1_", {1: "Anders Holmqvist", 2: "529-41-7730", 3: "Boat restoration", 4: "336612", 5: "Lodestar Marine Refinish", 6: "881204467", 7: "90 Drydock Rd", 8: "Rockport, TX 78382", 10: "64,870"}),
    ["Anders", "Holmqvist", "529-41-7730", "Lodestar Marine Refinish", "881204467", "90 Drydock Rd", "Rockport", "78382"], ["Boat restoration", "3 3 6 6 1 2", "64,870"], [0])
make("fw2", {**P(1, "f1_", W := {"01": "418-66-2093", "02": "74-2290016", "03": "Gulf Lantern Architects PLLC\n1200 Ocean Drive\nCorpus Christi, TX 78404", "04": "GL-20931", "05": "Marisol T", "06": "Echeverria",
        "08": "3317 Saltgrass Way Apt 22C\nCorpus Christi, TX 78411", "09": "91,450.00", "10": "12,006.00", "29": "TX", "30": "17-4429008", "33": "91,300.00"}), **P(2, "f2_", W)},
    ["418-66-2093", "74-2290016", "Gulf Lantern Architects", "1200 Ocean Drive", "78404", "GL-20931", "Marisol", "Echeverria", "3317 Saltgrass Way", "78411", "17-4429008"],
    ["91,450.00", "12,006.00", "91,300.00", "Wages, tips, other compensation", "Social security wages"], [1, 2])
make("f1120s", P(0, "f1_", {4: "Juniper Mesa Outfitters Inc", 5: "448 Canyon Rim Rd", 6: "5", 7: "Moab", 8: "UT", 10: "84532", 11: "03/01/2016", 12: "459110", 13: "871450229", 14: "02/11/2016", 15: "1,904,337", 19: "2,410,655",
        54: "124000054", 55: "5501938827", 57: "Cordelia Vance", 58: "P01883320", 59: "Red Arch Accounting LLC", 60: "870912245", 61: "77 Main St, Moab, UT 84532", 62: "435-555-0144"}),
    ["Juniper Mesa Outfitters", "448 Canyon Rim Rd", "Moab", "84532", "871450229", "124000054", "5501938827", "Cordelia", "Vance", "P01883320", "Red Arch Accounting", "870912245", "77 Main St", "435-555-0144"],
    ["459110", "1,904,337", "2,410,655", "UT"], [0])
make("f1065sk1", P(0, "f1_", {6: "46-8812007", 7: "Tidewater Orchard Partners LP\n605 Quay Street\nBeaufort, SC 29902", 8: "Kansas City, MO", 9: "529-41-7730", 10: "Anders Holmqvist\n3317 Saltgrass Way\nCorpus Christi, TX 78411",
        11: "88-1204467", 12: "Lodestar Marine Refinish", 34: "14,220", 35: "3,075"}),
    ["46-8812007", "Tidewater Orchard Partners", "605 Quay Street", "29902", "529-41-7730", "Anders", "Holmqvist", "3317 Saltgrass Way", "78411", "88-1204467", "Lodestar Marine Refinish"], ["14,220", "3,075", "Kansas City, MO"], [0])
make("f1120ssk", P(0, "f1_", {"06": "87-1450229", "07": "Juniper Mesa Outfitters Inc\n448 Canyon Rim Rd\nMoab, UT 84532", "08": "Ogden, UT", 11: "640-28-7715", 12: "Ezekiel Thornbury\n9 Slickrock Ct\nMoab, UT 84532", 13: "92-3310048", 14: "Thornbury Family Trust", 21: "58,119"}),
    ["87-1450229", "Juniper Mesa Outfitters", "448 Canyon Rim Rd", "84532", "640-28-7715", "Ezekiel", "Thornbury", "9 Slickrock Ct", "92-3310048"], ["58,119", "Ogden, UT"], [0])
make("f1041sk1", P(0, "f1_", {6: "92-3310048", 7: "Thornbury Family Trust", 8: "Philippa Osgood\n410 Larkspur Ln\nProvo, UT 84604", 10: "640-28-7715", 11: "Ezekiel Thornbury\n9 Slickrock Ct\nMoab, UT 84532", 12: "7,402"}),
    ["92-3310048", "Thornbury", "Philippa", "Osgood", "410 Larkspur Ln", "84604", "640-28-7715", "Ezekiel", "9 Slickrock Ct", "84532"], ["7,402"], [0])
for f, z in [("f8879", ""), ("f8879-2021", "0")]:
    make(f, P(0, "f1_", {f"{z}2": "Marisol T Echeverria", f"{z}3": "418-66-2093", f"{z}4": "Anders Holmqvist", f"{z}5": "529-41-7730", f"{z}7": "88,214", "12": "Pettibone & Lark CPAs"}),
        ["Marisol", "Echeverria", "418-66-2093", "Anders", "Holmqvist", "529-41-7730", "Pettibone & Lark"], ["88,214"], [0])

WHO = {"n": "Dashiell Okonkwo", "s": "712 Fernbrook Ave Unit 4", "c": "Savannah, GA 31405", "t": "671-40-2288"}
REC = ["Dashiell", "Okonkwo", "712 Fernbrook Ave", "31405", "671-40-2288"]
both("f1098", {1: "2025", 2: "Palmetto Hearth Lending\n3 Bull Street\nSavannah, GA 31401\n912-555-0133", 3: "58-2207714", 4: WHO["t"], 5: WHO["n"], 6: WHO["s"], 7: WHO["c"], 10: "88014427196", 11: "13,882.40", 12: "288,015.00", 17: "Lot 9 Marsh Hen Trail\nTybee Island, GA 31328"},
    REC + ["Marsh Hen Trail", "Tybee Island", "31328", "Palmetto Hearth Lending", "3 Bull Street", "31401", "912-555-0133", "58-2207714", "88014427196"], ["13,882.40", "288,015.00"])
PAY = "Coastal Heron Financial\n88 River Street\nSavannah, GA 31401\n912-555-0107"; PH = ["Coastal Heron Financial", "88 River Street", "31401", "912-555-0107", "58-9920031"]
both("f1099int", {1: PAY, 2: "58-9920031", 3: WHO["t"], 4: WHO["n"], 5: WHO["s"], 6: WHO["c"], 7: "CH-4471902", 10: "1,318.22", 23: "GA", 25: "7719920-K", 27: "52.10"}, REC + PH + ["CH-4471902", "7719920-K"], ["1,318.22", "52.10", "Interest income"])
both("f1099div", {1: "2025", 2: PAY, 3: "58-9920031", 4: WHO["t"], 5: WHO["n"], 6: WHO["s"], 7: WHO["c"], 8: "CH-4471902", 9: "2,740.15", 10: "2,105.00", 27: "GA", 29: "7719920-K", 31: "88.04"}, REC + PH + ["CH-4471902", "7719920-K"], ["2,740.15", "2,105.00", "88.04"])
both("f1099nec", {1: "2025", 2: "Magnolia Stagecraft Co\n19 Bay Lane\nSavannah, GA 31401", 3: "58-3017742", 4: WHO["t"], 5: WHO["n"], 6: WHO["s"], 7: WHO["c"], 8: "V-30118", 9: "22,600.00", 12: "610.00", 14: "GA 2281907-QT", 16: "22,600.00"},
    REC + ["Magnolia Stagecraft", "19 Bay Lane", "31401", "58-3017742", "V-30118", "2281907-QT"], ["22,600.00", "610.00", "Nonemployee compensation"])
both("f1099msc", {1: "2025", 2: "Magnolia Stagecraft Co\n19 Bay Lane\nSavannah, GA 31401", 3: "58-3017742", 4: WHO["t"], 5: WHO["n"], 6: WHO["s"], 7: WHO["c"], 8: "V-30118", 9: "9,600.00", 24: "GA 2281907-QT", 26: "9,600.00"},
    REC + ["Magnolia Stagecraft", "19 Bay Lane", "31401", "58-3017742", "V-30118", "2281907-QT"], ["9,600.00", "Rents"])
both("f1099r", {1: PAY, 2: "58-9920031", 3: WHO["t"], 4: WHO["n"], 5: WHO["s"], 6: WHO["c"], 7: "IRA-5520417", 8: "18,000.00", 9: "18,000.00", 14: "7", 24: "GA/7719920-K"}, REC + PH + ["IRA-5520417", "7719920-K"], ["18,000.00", "Gross distribution"], "0")
both("f1099b", {1: PAY, 2: "58-9920031", 3: WHO["t"], 4: WHO["n"], 5: WHO["s"], 6: WHO["c"], 7: "CH-4471902", 9: "GA", 11: "7719920-K", 16: "100 sh. Borealis Mining", 17: "02/14/2023", 18: "08/19/2025", 19: "7,310.00", 20: "5,115.00"}, REC + PH + ["CH-4471902", "7719920-K"],
    ["7,310.00", "5,115.00", "02/14/2023", "08/19/2025", "Proceeds"])
both("f1099g", {1: "2025", 2: "Georgia Department of Labor\n148 Andrew Young Blvd\nAtlanta, GA 30303", 3: "58-6002045", 4: WHO["t"], 5: WHO["n"], 6: WHO["s"], 7: WHO["c"], 8: "UI-9920417", 9: "4,380.00", 17: "GA", 19: "6002045-G"},
    REC + ["148 Andrew Young Blvd", "30303", "58-6002045", "UI-9920417"], ["4,380.00", "Unemployment compensation"])
both("f1099k", {1: "2025", 2: "Ledgerline Payments Inc\n500 Mission Plaza\nSan Jose, CA 95110\n408-555-0166", 3: WHO["n"], 4: WHO["s"], 5: WHO["c"], 6: "Ledgerline Payments 408-555-0166", 7: "MID-77120934", 8: "77-3019985", 9: WHO["t"], 10: "31,775.00", 12: "5732", 15: "2,410.00", 27: "GA", 29: "3019985-P"},
    REC + ["Ledgerline Payments", "500 Mission Plaza", "95110", "408-555-0166", "MID-77120934", "77-3019985", "3019985-P"], ["31,775.00", "2,410.00", "5732", "January"])

S1 = lambda d, i=0: {(0, f"Slip1{k}", i): v for k, v in d.items()}
CO = ["Spruce Harbour Boatworks", "14 Wharf Street", "B3J 1S4"]; ME = ["Théodore", "LAVALLÉE", "61 Citadel Crescent", "B3H 2N7", "130692544"]
A1, A2 = "61 Citadel Crescent", "Halifax NS  B3H 2N7"
make("t4", {**S1({"EmployersName": "Spruce Harbour Boatworks Ltd.\n14 Wharf Street\nHalifax NS B3J 1S4", "Year": "2025", "Box54": "774120986RP0001", "Box12": "130692544", "Box14": "71,905.12", "Box22": "13,440.00", "Box44": "588.00", "LastName": "LAVALLÉE", "FirstName": "Théodore", "Address": f"{A1}\n{A2}"}),
           **S1({"EmployersName": "Spruce Harbour Boatworks Ltd.", "Year": "2025", "Box54": "774120986RP0001", "Box12": "046454286", "Box14": "48,112.90", "LastName": "ABERNATHY", "FirstName": "Wren", "Address": "7 Kelp Lane\nLunenburg NS  B0J 2C0"}, 1)},
    CO + ME + ["774120986RP0001", "046454286", "ABERNATHY", "Wren", "7 Kelp Lane", "B0J 2C0"], ["71,905.12", "13,440.00", "588.00", "48,112.90"], [0])
make("t4a", S1({"EmployersName": "Spruce Harbour Boatworks Ltd.", "Year": "2025", "EmployersAccount": "774120986RP0002", "SIN": "130692544", "Line16": "8,250.00", "LastName": "LAVALLÉE", "FirstName": "Théodore", "Address": f"{A1}\n{A2}"}),
    CO[:1] + ME + ["774120986RP0002"], ["8,250.00"], [0])
make("t5", S1({"Year": "2025", "Box24": "1,911.20", "Box13": "377.45", "Box22": "130692544", "RecipientNameAdd": f"LAVALLÉE, Théodore\n{A1}\n{A2}", "PayersName": "Fundy Shore Credit Union\n200 Barrington Street\nHalifax NS  B3J 1Z2"}),
    ME + ["Fundy Shore Credit Union", "200 Barrington Street", "B3J 1Z2"], ["1,911.20", "377.45"], [0])
make("t3", S1({"Year": "2025", "Name": "LAVALLÉE, Théodore", "Address": f"{A1}\n{A2}", "TrustName": "Abernathy Family Trust\n9 Lighthouse Road\nLunenburg NS  B0J 2C0", "Box12": "130692544", "Box14": "T27719044", "Amount1": "1,266.30"}),
    ME + ["Abernathy Family", "9 Lighthouse Road", "B0J 2C0", "T27719044"], ["1,266.30"], [0])
make("t5013", S1({"FiscalDate": "2025 12 31", "FilersName": "Sable Tide Fisheries LP\n3 Cannery Row\nYarmouth NS  B5A 1G6", "Box001": "835502117RZ0001", "Box006": "130692544", "Name": "LAVALLÉE, Théodore", "Address": f"{A1}\n{A2}", "Box020": "19,040.00"}),
    ME + ["Sable Tide Fisheries", "3 Cannery Row", "B5A 1G6", "835502117RZ0001"], ["19,040.00"], [0])
make("t2", {**P(8, "", {"Field_950": "Farraday", "Field_951": "Imogen", "Field_954": "President", "Field_956": "9025550148", "Field_958": "Barnaby Quill", "Field_959": "9025550191"}), **P(0, "", {"BusinessNumber_RC1": "774120986", "BusinessNumber_RC": "RC", "BusinessNumber_RC2": "0001", "Field_002_line1": "Spruce Harbour Boatworks Ltd.", "Field_011": "14 Wharf Street", "Field_015": "Halifax", "PostalCode_ZIP": "B3J1S4",
        "Field_021": "Imogen Farraday", "Field_022": "PO Box 2216", "Field_025": "Dartmouth", "Text_028": "B2W3Y3", "FromDate": "20250101", "ToDate": "20251231"})},
    ["9025550148", "Barnaby", "Quill", "9025550191", "774120986", "Spruce Harbour Boatworks", "14 Wharf Street", "Halifax", "Imogen", "Farraday", "PO Box 2216", "Dartmouth", "B3J1S4", "B2W3Y3"], ["Corporation's name", "City", "President"], [0, 8])
make("t1", {**P(0, "", {"ID_FirstNameInitial": "Théodore", "ID_LastName": "Lavallée", "ID_MailingAddress": "61 Citadel Crescent", "ID_City": "Halifax", "PostalCode": "B3H2N7", "EmailAddress": "theo.l@example.ca", "DateBirth_Comb": "19790422", "Spouse_First_Name": "Solange", "Amount": "52,300.00"}),
            (0, "NumericField_Comb9_CaptionTop_Field", 0): "130692544", (0, "NumericField_Comb9_CaptionTop_Field", 1): "046454286"},
    ["Théodore", "Lavallée", "61 Citadel Crescent", "Halifax", "B3H2N7", "theo.l@example.ca", "1 9 7 9 0 4 2 2", "19790422", "Solange", "130692544", "046454286"], ["52,300.00", "Email address"], [0])

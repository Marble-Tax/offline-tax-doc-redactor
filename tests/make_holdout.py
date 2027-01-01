"""Second fixture set, written after the rules, to measure how they generalise.
Same usage as make_fixtures.py."""
import runpy, sys, pathlib
g = runpy.run_path(str(pathlib.Path(__file__).with_name("make_fixtures.py")))
fill, page, P = g["fill"], g["page"], g["P"]

fill("f1040sc", "h-schedule-c", P(0, {"f1_1": "Renata Kowalczyk", "f1_2": "298-44-7710", "f1_3": "Residential landscaping", "f1_4": "561730", "f1_5": "Green Fern Gardens", "f1_6": "83-2219045",
    "f1_7": "2207 Orchard Hill Rd", "f1_8": "4", "f1_9": "Boise", "f1_10": "ID", "f1_11": "83702", "f1_13": "184,220", "f1_20": "3,110"}),
    hide=["Renata", "Kowalczyk", "298-44-7710", "Green Fern Gardens", "83-2219045", "2207 Orchard Hill Rd", "Boise", "83702"], keep=["Residential landscaping", "561730", "184,220", "3,110"], pages=[0])
fill("f1120ssk", "h-k1-1120s", P(0, {"f1_06": "36-4410982", "f1_07": "Tallgrass Millwork Inc.\n5150 Industrial Pkwy\nFargo, ND 58102", "f1_08": "Kansas City, MO", "f1_11": "502-88-1346",
    "f1_12": "Deshawn Okafor\n19 Prairie Ct\nMoorhead, MN 56560", "f1_21": "72,904", "f1_16": "40.0000"}),
    hide=["36-4410982", "Tallgrass Millwork", "5150 Industrial Pkwy", "58102", "502-88-1346", "Deshawn", "Okafor", "19 Prairie Ct", "56560"], keep=["72,904", "40.0000", "Kansas City, MO"], pages=[0])
fill("f8879", "h-8879", P(0, {"f1_2": "Hugo Lindqvist", "f1_3": "611-20-5583", "f1_4": "Anneke Lindqvist", "f1_5": "611-20-9914", "f1_7": "143,905", "f1_12": "Calloway & Byrne CPAs"}),
    hide=["Hugo", "Lindqvist", "611-20-5583", "Anneke", "611-20-9914", "Calloway & Byrne"], keep=["143,905"], pages=[0])
fill("f1098", "h-1098", P(1, {"f1_2": "Summit Ridge Mortgage Co\nPO Box 88120\nDenver, CO 80202", "f1_3": "84-1120093", "f1_4": "298-44-7710", "f1_5": "Renata Kowalczyk", "f1_6": "2207 Orchard Hill Rd #4",
    "f1_7": "Boise, ID 83702", "f1_10": "7731904420", "f1_11": "11,482.09", "f1_12": "301,552.00"}),
    hide=["Summit Ridge Mortgage", "PO Box 88120", "80202", "84-1120093", "298-44-7710", "Renata", "Kowalczyk", "2207 Orchard Hill Rd", "83702", "7731904420"], keep=["11,482.09", "301,552.00"], pages=[1])
fill("f1120s", "h-1120s", P(0, {"f1_04": "Tallgrass Millwork Inc.", "f1_05": "5150 Industrial Pkwy", "f1_06": "12", "f1_07": "Fargo", "f1_08": "ND", "f1_10": "58102", "f1_11": "01/01/2015", "f1_12": "321910", "f1_13": "36-4410982",
    "f1_15": "2,204,118", "f1_17": "1,980,400"}), hide=["Tallgrass Millwork", "5150 Industrial Pkwy", "Fargo", "58102", "36-4410982"], keep=["2,204,118", "1,980,400", "321910"], pages=[0])
fill("f1041sk1", "h-k1-1041", P(0, {"f1_6": "92-6003317", "f1_7": "The Lindqvist Family Trust", "f1_8": "Ingrid Solheim\n77 Fjord Way\nDuluth, MN 55802", "f1_10": "611-20-5583", "f1_11": "Hugo Lindqvist\n8 Birch Ln\nDuluth, MN 55803", "f1_12": "6,733"}),
    hide=["92-6003317", "Lindqvist", "Ingrid", "Solheim", "77 Fjord Way", "55802", "611-20-5583", "Hugo", "8 Birch Ln", "55803"], keep=["6,733"], pages=[0])

L = lambda *a: list(a)
page("h-w2-payroll", [L((40, "a Employee's SSN"), (200, "b Employer ID number (EIN)"), (380, "1 Wages, tips, other comp."), (490, "2 Federal income tax withheld")),
    L((40, "502-88-1346"), (200, "36-4410982"), (380, "61,300.18"), (490, "7,015.40")), "",
    L((40, "c Employer's name, address, and ZIP code"), (380, "3 Social security wages")), L((40, "TALLGRASS MILLWORK INC"), (380, "61,300.18")), L((40, "5150 INDUSTRIAL PKWY")), L((40, "FARGO ND 58102")), "",
    L((40, "e Employee's name, address, and ZIP code")), L((40, "DESHAWN T OKAFOR")), L((40, "19 PRAIRIE CT")), L((40, "MOORHEAD MN 56560")), "",
    L((40, "15 State"), (90, "Employer's state ID no."), (200, "16 State wages, tips, etc.")), L((40, "ND"), (90, "4410982-01"), (200, "61,300.18")), "Form W-2 Wage and Tax Statement 2024"],
    ["502-88-1346", "36-4410982", "TALLGRASS MILLWORK", "5150 INDUSTRIAL PKWY", "FARGO", "DESHAWN", "OKAFOR", "19 PRAIRIE CT", "MOORHEAD", "4410982-01"], ["61,300.18", "7,015.40"], size=8, lead=11)
page("h-quickbooks-tb", [L((230, "Riverbend Veterinary Clinic")), L((262, "Trial Balance")), L((240, "As of December 31, 2024")), L((54, "Accrual Basis")), "", L((400, "DEBIT", 1), (500, "CREDIT", 1))] +
    [L((54, a), (400, b, 1), (500, c, 1)) for a, b, c in [("First National Operating (3317)", "81,204.55", ""), ("Undeposited Funds", "1,090.00", ""), ("Inventory Asset", "22,410.00", ""), ("Loan to Okafor", "15,000.00", ""),
    ("Shareholder Distributions:D. Okafor", "40,000.00", ""), ("Shareholder Distributions:L. Marchetti", "40,000.00", ""), ("Visa - 8846", "", "3,902.11"), ("Ford Credit - F150", "", "28,440.00"), ("Sales:Boarding", "", "190,221.00"),
    ("Payroll Expenses:Wages", "402,118.90", ""), ("Legal - Marchetti & Sons", "3,500.00", ""), ("TOTAL", "605,323.45", "605,323.45")]],
    ["Riverbend Veterinary", "3317", "Okafor", "Marchetti", "8846"], ["Undeposited Funds", "Inventory Asset", "81,204.55", "605,323.45", "Sales:Boarding", "190,221.00", "December 31, 2024", "Payroll Expenses:Wages"])
page("h-general-ledger", ["Tallgrass Millwork Inc.", "General Ledger", "January - December 2024", "", "5100 Subcontractors"] +
    [L((54, d), (110, t), (160, n), (260, m), (540, a, 1)) for d, t, n, m, a in [("01/12/2024", "Check", "Luis Ferreira", "Cabinet install - Ferreira", "2,400.00"), ("02/03/2024", "Bill", "Nguyen Woodcraft", "Inv 20931", "8,110.00"),
    ("03/19/2024", "ACH", "Brigid O'Malley", "design work 1099", "1,875.50"), ("04/02/2024", "Check", "Estate of Carl Jensen", "deposit refund", "600.00"), ("06/28/2024", "Zelle", "Luis F. 701-555-0177", "punch list", "450.00")]] + [L((54, "Total 5100 Subcontractors"), (540, "13,435.50", 1))],
    ["Tallgrass Millwork", "Luis", "Ferreira", "Nguyen", "Brigid", "O'Malley", "Carl Jensen", "701-555-0177"], ["5100", "01/12/2024", "2,400.00", "13,435.50", "Inv 20931", "Subcontractors"], size=8)
page("h-engagement", ["Calloway & Byrne CPAs", "410 Front Street, Suite 900, Duluth, MN 55802", "", "Hugo and Anneke Lindqvist", "8 Birch Ln", "Duluth, MN 55803", "", "Dear Hugo and Anneke:", "",
    "This letter confirms our engagement to prepare your 2024 Form 1040. Anneke's brother, Nils", "Aaberg, remains trustee. Fees are estimated at $2,750. Section 199A may apply to rental income.", "Please upload documents before March 15, 2025. Questions? Call Siobhan at (218) 555-0160.", "", "Sincerely,", "Siobhan Byrne, CPA"],
    ["Calloway & Byrne", "410 Front Street", "Hugo", "Anneke", "Lindqvist", "8 Birch Ln", "55803", "Nils", "Aaberg", "Siobhan", "(218) 555-0160"], ["$2,750", "Section 199A", "Form 1040", "March 15, 2025", "rental income"], size=10, lead=15)
page("h-depreciation", ["Green Fern Gardens", "Depreciation Schedule", "For the year ended 12/31/2024", "", L((54, "Asset"), (240, "Date"), (340, "Cost", 1), (440, "Depr", 1))] +
    [L((54, a), (240, b), (340, c, 1), (440, d, 1)) for a, b, c, d in [("2021 Toyota Tacoma", "05/02/2021", "31,400.00", "3,618.00"), ("John Deere mower", "04/11/2022", "4,250.00", "612.00"), ("Shed at 2207 Orchard Hill Rd", "09/30/2020", "12,000.00", "308.00")]],
    ["Green Fern Gardens", "2207 Orchard Hill Rd"], ["31,400.00", "3,618.00", "05/02/2021", "2021 Toyota Tacoma"])
page("h-bank", ["Summit Ridge Bank", "RENATA KOWALCZYK", "2207 ORCHARD HILL RD", "BOISE ID 83702", "", "Account Number: 00441 907 3321", "Statement Period 11/01/2024 - 11/30/2024", "", "11/04 Zelle payment to Tomasz K            250.00", "11/08 Direct deposit Green Fern Gardens     4,120.00", "11/15 Transfer to savings ...6620        500.00", "Ending balance 7,904.16"],
    ["Summit Ridge Bank", "RENATA", "KOWALCZYK", "2207 ORCHARD HILL RD", "83702", "00441 907 3321", "Tomasz", "Green Fern Gardens", "6620"], ["4,120.00", "7,904.16", "11/01/2024", "Direct deposit"])

"""DDRF-2 form geometry in PDF points from the upper left of each page."""
import re

FIELDS = []


def add(label, x, y, right, h=10, key=None, kind="text"):
    key = key or re.sub("[^a-z0-9]+", "_", label.lower()).strip("_")
    FIELDS.append(dict(id=key, label=label, page=page, section=section,
                       x=x, y=y, w=round(right-x, 2), h=h, type=kind))


def box(label, x, y, key=None):
    add(label, x, y, x+6, 6, key, "checkbox")


def pair(label, yes, no, y):
    box(label+" yes", yes, y)
    box(label+" no", no, y)


def organs(prefix, xs, y):
    for name, x in zip(("Kidneys","Liver","Pancreas","Cornea","Bones","Lungs","Others"), xs):
        box(prefix+" "+name, x, y)
    add(prefix+" other details", 505, y-2, 549)


page = 0
section = "Referral information"
add("Deceased donor registry no.",429,153,563,9)
add("Responding OPO",108,177,358)
add("OPO donor no.",430,177,563)
add("Referring hospital",114,188,358,19)
for name, x in zip(("ICU","ER","Ward"),(366,402,438)):
    box(name,x,199.5)
add("Specify ward",509,198,563)
add("Referral date",155,209,358)
add("Referral time",468,209,563)
add("Name of referring person",142,220,358)
add("Position",402,220,563)

section = "Donor information"
add("Donor name",37,256,563,13)
add("Date of birth",135,272,291,13)
add("Age",319,272,380,13)
box("Male",388,282.5)
box("Female",388,293)
add("Nationality",464,282,563,18)
for name,x in zip(("Single","Married","Separated","Widow","Co-habitation"),(37,79,127,182,228)):
    box(name,x,314.5)
add("Religion",295,314,430,12)
add("Occupation",434,314,563,12)
add("Address",37,338,563)
add("Admission diagnosis",35,359,291)
add("Admission date",295,359,430)
add("Admission time",434,359,563)
add("Nature of injury",111,379,280)
add("Time of injury",344,379,469)
add("Place of injury",104,390,280)
add("Date of injury",342,390,463)
add("History of present illness",144,411,543)
for i in (2,3):
    add(f"History of present illness line {i}",48,422+(i-2)*11,542,9)

section = "Medical and social history"
for name,y in (("HPN",469.5),("DM",516),("PTB",562.5)):
    pair(name,81 if name=="PTB" else 83,113 if name=="PTB" else 115,y)
    if name!="PTB":
        add(name+" since",256 if name=="HPN" else 238,y-2,395 if name=="HPN" else 421)
    med_y = y if name=="PTB" else y+15.5
    pair(name+" with medications",249 if name=="PTB" else 235,281 if name=="PTB" else 267,med_y)
    add(name+" medication details",364 if name=="PTB" else 352,med_y-2,440 if name=="PTB" else 405)
    add(name+" duration",334,med_y+13.5,425)
for name,y in (("STD",593.5),("CA",609),("Renal disease",624.5),("Liver disease",640.5)):
    pair(name,81 if y<620 else 133,113 if y<620 else 181,y)
for name,x in zip(("HPN","DM","CVD","Renal disease","Other"),(109,181,253,325,109)):
    box("Family history "+name,x,679.5 if name=="Other" else 667.5)
add("Family history details",186,677,406)
section = "Physical assessment"
for i,name in enumerate(("Tattoos","Jaundice","Laceration","Bruises","Piercings","Scars","Lesions","Fractures")):
    y = round(704.8+i*11.9,1)
    pair(name,145,181,y)
    add(name+" details",271,y-2,423)

page = 1
section = "Clinical profile"
for label,x,y in (("Standard donor",85,63),("Extended criteria donor",85,73),
                  ("CVA",187,73),("HTN",221,73),("CREA > 1.5 mg/dL",257,73),
                  ("Donation after cardiac death",85,83),("Unsuccessful CPR",213,83),
                  ("Cardiac arrest after BD",293,83),("Cardiac arrest intra-OP",392,83)):
    box(label,x,y)
add("CREA details",364,70,462)
for sign,y,xs in (("+",94,(113,160,218,280)),("-",106,(113,161,217,279))):
    for group,x in zip(("O","A","B","AB"),xs):
        box("ABO "+group+sign,x,y,"abo_"+group.lower()+("pos" if sign=="+" else "neg"))
for event,yes,no,y,left,xs in (
    ("Hypotension",181,150,119.5,439,[323,314,348]),
    ("Hypertension",217,181,154,462,[360,351,384]),
    ("CP arrest",217,181,190.5,463,[360,351,374,383,384]),
    ("Blood transfusion",253,215,250.5,475,[384,360,351])):
    pair(event,yes,no,y)
    labels = ["Date","Time","Duration in minutes","Time revived","Medicine administered"]
    if event=="Blood transfusion":
        labels=["Blood product","Date","Time"]
    elif event!="CP arrest":
        labels=["Date","Time","Medicine administered"]
    for i,(name,x) in enumerate(zip(labels,xs)):
        add(event+" "+name,x,y-2+12*i,left)

section = "Brain death and consent"
for n,y in ((1,307),(2,319)):
    add(f"Declaration {n} date",200,y,266)
    add(f"Declaration {n} time",336,y,402)
organs("Consent",[92,141,179,245,308,369,434],333)
for name,y,x in (("Legal next of kin",346,145),("Witness 1",362,108),("Witness 2",377,108)):
    add(name,x,y,301)
    add(name+" relationship",360,y,476)

section = "Contraptions"
box("Nasal cannula",181,408.5)
add("Nasal cannula details",244,406,333)
add("Oxygen LPM",357,406,450)
box("Mechanical ventilator",181,420.5)
box("Ambubag",181,432.5)
for i,name in enumerate(("NGT","Tracheostomy","Vascular access","Peripheral lines","Drains","Foley catheter")):
    y=round(444.5+i*11.9,1)
    pair(name,181,217,y)
    if name in ("Vascular access","Drains"):
        add(name+" details",294,y-2,446)


def labs(title, names, bounds, xs, dates=True):
    global section
    section = title
    a,b,c,d=xs
    if dates:
        for name,top,bottom in zip(("date","time"),bounds,bounds[1:]):
            for n,(x,end) in enumerate(((a,b),(b,c)),1):
                add(f"{title} {name} {n}",x+1,top+.5,end-1,bottom-top-1)
        bounds=bounds[2:]
    for name,top,bottom in zip(names,bounds,bounds[1:]):
        for suffix,x,end in (("1",a,b),("2",b,c),("remarks",c,d)):
            add(f"{name} {suffix}",x+1,top+.5,end-1,bottom-top-1)


left_cols=(148.5,198,243.5,316.5)
right_cols=(407.5,441.5,478.5,565)
rows=[528,540.5,553.5,564.5,575.5,587,598,608.5,619.5,630,641.5,652.5,663.5,674.5,684.5,695.5,706.5,717.5,728.5]
labs("Urinalysis",["Urine color","Clarity","Specific gravity","Urine pH","Urine protein","Urine glucose","Urine blood","Ketone","Nitrite","Bilirubin","Urobilinogen","Urine WBC","Urine RBC","Epithelial cells","Bacteria","CHON CREA ratio"],rows,left_cols)
labs("Blood chemistry",["Albumin","AlkPhos","BUN","Chol","Cl","Crea","HbA1C","K","RBS","SGOT AST","SGPT ALT","Na","Triglycerides","Uric acid"],rows,right_cols)
rows=[728.5,739.5,750,759.5,769.5,779.5,789,798.5,808.5]
labs("Hematology",["WBC","Neutro","Lympho","Mono","Eos","Baso"],rows,left_cols)
labs("ABG",["pH","pCO2","pO2","HCO3","BE","O2Sat"],rows,right_cols)
page=2
labs("Hematology",["RBC","Hgb","Hct","Plt"],[50,60.5,74.5,85.5,96],left_cols,False)
labs("Cultural studies",["Blood culture","Urine culture"],[50,60.5,74.5,85.5,96],right_cols)
labs("Virals",["HBsAg","Anti HBS","Anti HBc","Anti HCV","HIV","CMV IgG","EBV IgG","VDRL RPR","Malarial smear"],[96,105.5,120.5,130,139.5,149.5,159.5,169,179,188.5,198.5,209.5],left_cols)
section="HLA typing"
add("HLA date",376,106,406,13)
for name,top,end in zip(("A","B","DR","DQ"),(120.5,139.5,159.5,178.5),(139.5,159.5,178.5,198.5)):

    add("HLA "+name+" result",409,top+1,563,end-top-2)
section="Other diagnostic tests"
for name,y in (("CT scan",223),("Chest X-ray",266.5),("Ultrasound",310)):
    add(name+" date",186,y,563)
    add(name+" impression",36,y+20,563,22)


def grid(title,names,xs,ys):
    global section
    section=title
    for i,(top,bottom) in enumerate(zip(ys,ys[1:]),1):
        for name,x,end in zip(names,xs,xs[1:]):
            add(f"{title} {i} {name}",x+1,top+.5,end-1,bottom-top-1)


grid("Medications administered",["Date","Time","Drug","Dosage","Preparation"],[30.5,93.5,169.5,332.5,419,565],[375,385.5,396.5,407.5,418.5,429.5])
grid("Hemodynamics",["Date","Time","BP","HR","RR","O2 Sat","Input","Output","Remarks"],[30.5,93.5,169.5,208.5,245.5,285.5,332.5,390.5,457.5,565],[452.5,463,473.5,484.5,495,506,517.5,528,539])
section="Organ recovery"
for name,y in (("Retrieval surgeon",565),("Internist",579),("Anesthesiologist",593)):
    add(name,195,y,563,11)
for name,y in (("Aortic clamping",619),("Warm ischemia",631),("Cold ischemia",645)):
    add(name+" date",195,y,434,11)
    add(name+" time",437,y,563,11)
organs("Recovered",[68,134,186,248.5,310,369,433.5],672)
section="Provider information"
add("Provider name",37,708,434,13)
add("Provider ID no.",438,708,563,13)
add("Provider date",37,735,326,13)
add("Provider time",329,735,563,13)


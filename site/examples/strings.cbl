      *> String verbs: UNSTRING, INSPECT, STRING and reference
      *> modification.
       IDENTIFICATION DIVISION.
       PROGRAM-ID. STRINGS.
       DATA DIVISION.
       WORKING-STORAGE SECTION.
       01 CSV-LINE      PIC X(40) VALUE "LOVELACE,ADA,1815,LONDON".
       01 LAST-NAME     PIC X(12).
       01 FIRST-NAME    PIC X(12).
       01 BORN          PIC X(4).
       01 CITY          PIC X(12).
       01 GREETING      PIC X(40) VALUE SPACES.
       01 VOWELS        PIC 99 VALUE 0.
       01 SHOUT         PIC X(30) VALUE "the quick brown fox".
       PROCEDURE DIVISION.
           UNSTRING CSV-LINE DELIMITED BY ","
               INTO LAST-NAME FIRST-NAME BORN CITY
           END-UNSTRING
           DISPLAY "NAME:   " FIRST-NAME LAST-NAME
           DISPLAY "BORN:   " BORN " IN " CITY
           STRING "HELLO, " DELIMITED BY SIZE
                  FIRST-NAME DELIMITED BY SPACE
                  "!" DELIMITED BY SIZE
                  INTO GREETING
           END-STRING
           DISPLAY GREETING
           INSPECT SHOUT TALLYING VOWELS FOR ALL "o"
           DISPLAY "LETTER O APPEARS " VOWELS " TIMES"
           INSPECT SHOUT REPLACING ALL " " BY "_"
           DISPLAY SHOUT
           DISPLAY "FIRST WORD: " SHOUT(1:3)
           DISPLAY "LAST WORD:  " SHOUT(17:3)
           STOP RUN.

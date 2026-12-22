      *> fails: output
       IDENTIFICATION DIVISION.
       PROGRAM-ID. POSTAGE-DUE.
       DATA DIVISION.
       WORKING-STORAGE SECTION.
       01 WEIGHT         PIC 9(3)  VALUE 12.
       01 POSTAGE        PIC 99V99.
       01 POSTAGE-OUT    PIC Z9.99.
       PROCEDURE DIVISION.
           EVALUATE WEIGHT
               WHEN 0           MOVE 0 TO POSTAGE
               WHEN 1 THRU 6    MOVE 4.50 TO POSTAGE
               WHEN 6 THRU 20   MOVE 9.25 TO POSTAGE
               WHEN OTHER       MOVE 31.00 TO POSTAGE
           END-EVALUATE
           MOVE POSTAGE TO POSTAGE-OUT
           DISPLAY WEIGHT " KG " POSTAGE-OUT
           STOP RUN.

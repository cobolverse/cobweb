      *> fails: rule
       IDENTIFICATION DIVISION.
       PROGRAM-ID. STOCK.
       DATA DIVISION.
       WORKING-STORAGE SECTION.
       01 ITEM-NAME      PIC X(10).
       01 ITEM-COUNT     PIC 9(4).
       PROCEDURE DIVISION.
           DISPLAY "[BOLT      ] 0042"
           STOP RUN.
